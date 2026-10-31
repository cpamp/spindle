//! Owns every running session: creation through a provider, I/O routing, stop escalation,
//! and status reporting. Sessions live in memory only; saved configuration lives in `store`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::providers::{LaunchRequest, ProviderError, ProviderRegistry};
use crate::domain::{ProviderId, ProviderInfo, SessionId, SessionInfo, SessionStatus};
use crate::storage::{StorageError, Store};
use crate::terminal::{AttachInfo, OutputSink, PtyError, SpawnSpec, TermSize, TerminalSession};

/// Stop escalation (Spec §5): Ctrl+C, then close the console, then kill the tree.
const INTERRUPT_GRACE: Duration = Duration::from_millis(500);
const CLOSE_GRACE: Duration = Duration::from_millis(2500);
/// How long `close` waits for a killed tree to be reported before removing the session anyway.
const KILL_GRACE: Duration = Duration::from_secs(5);

pub trait SessionEvents: Send + Sync {
    fn sessions_changed(&self, sessions: Vec<SessionInfo>);
}

#[derive(Debug, Clone)]
pub struct CreateSession {
    pub provider: ProviderId,
    pub title: Option<String>,
    /// `launch.cwd` may be empty, meaning the user's home folder.
    pub launch: LaunchRequest,
    pub size: TermSize,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("That session no longer exists.")]
    NotFound(SessionId),
    #[error("Working directory '{}' does not exist.", .0.display())]
    MissingCwd(PathBuf),
    #[error("Working directory '{}' is not a folder.", .0.display())]
    CwdNotDir(PathBuf),
    #[error("No working directory was given and no home folder was found.")]
    NoHomeDir,
    #[error("{0}")]
    Configuration(String),
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Pty(#[from] PtyError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

#[derive(Clone)]
pub struct SessionManager {
    pub(super) inner: Arc<Inner>,
}

pub(super) struct Inner {
    /// Saved configuration. Never holds runtime state.
    pub(super) store: Store,
    /// Serializes configuration changes with agent starts, so a check like "no agent in this
    /// workspace is running" stays true until the change is written.
    pub(super) lifecycle: Mutex<()>,
    pub(super) sessions: Mutex<BTreeMap<SessionId, Arc<Entry>>>,
    publish_lock: Mutex<()>,
    next_id: AtomicU64,
    pub(super) providers: ProviderRegistry,
    events: Box<dyn SessionEvents>,
}

pub(super) struct Entry {
    pub(super) title: Mutex<String>,
    pub(super) info: SessionInfo,
    /// Shared with the exit callback, which may run before the entry is registered.
    status: Arc<Mutex<SessionStatus>>,
    stop_requested: Arc<AtomicBool>,
    term: TerminalSession,
}

impl SessionManager {
    pub fn new(providers: ProviderRegistry, store: Store, events: Box<dyn SessionEvents>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                lifecycle: Mutex::new(()),
                sessions: Mutex::new(BTreeMap::new()),
                publish_lock: Mutex::new(()),
                next_id: AtomicU64::new(1),
                providers,
                events,
            }),
        }
    }

    pub fn create(&self, request: CreateSession) -> Result<SessionInfo, SessionError> {
        self.create_for_agent(request, None, None)
    }

    pub fn providers(&self) -> Vec<ProviderInfo> {
        self.inner.providers.all()
    }

    /// `resume` is a provider session ID to continue instead of starting fresh.
    pub(super) fn create_for_agent(
        &self,
        request: CreateSession,
        agent_id: Option<String>,
        resume: Option<&str>,
    ) -> Result<SessionInfo, SessionError> {
        let cwd = resolve_cwd(&request.launch.cwd)?;
        let launch = LaunchRequest {
            cwd: cwd.clone(),
            ..request.launch
        };
        let provider = self.inner.providers.get(request.provider);
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let mut spec = match resume {
            Some(id) => provider.resume_session(&launch, id)?,
            None => provider.new_session(&launch)?,
        };
        let attention = provider.attention_setup(id);
        spec.args.extend(attention.args);
        spec.env.extend(attention.env);

        let status = Arc::new(Mutex::new(SessionStatus::Running));
        let stop_requested = Arc::new(AtomicBool::new(false));
        let on_exit = {
            let inner = Arc::downgrade(&self.inner);
            let status = status.clone();
            let stop_requested = stop_requested.clone();
            Box::new(move |code: Option<u32>| {
                *lock(&status) = SessionStatus::Exited {
                    code,
                    stopped: stop_requested.load(Ordering::SeqCst),
                };
                tracing::info!(session = id, ?code, "session exited");
                if let Some(inner) = inner.upgrade() {
                    inner.publish();
                }
            })
        };

        let title = request
            .title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| default_title(&spec.program));
        let program = spec.program.display().to_string();
        let args = spec.args.clone();
        let term = TerminalSession::spawn(
            SpawnSpec {
                program: spec.program,
                args: spec.args,
                env: spec.env,
                cwd: spec.cwd,
                size: request.size,
            },
            on_exit,
        )?;
        tracing::info!(session = id, %program, pid = ?term.pid(), "session started");

        let info = SessionInfo {
            id,
            agent_id,
            provider_session_id: spec.provider_session_id,
            title,
            provider: request.provider,
            program,
            args,
            cwd: cwd.display().to_string(),
            pid: term.pid(),
            status: SessionStatus::Running,
            started_at_ms: now_ms(),
        };
        let entry = Arc::new(Entry {
            title: Mutex::new(info.title.clone()),
            info,
            status,
            stop_requested,
            term,
        });
        let info = entry.snapshot();
        lock(&self.inner.sessions).insert(id, entry);
        self.inner.publish();
        Ok(info)
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        self.inner.list()
    }

    pub fn attach(
        &self,
        id: SessionId,
        sink: Arc<dyn OutputSink>,
    ) -> Result<AttachInfo, SessionError> {
        Ok(self.get(id)?.term.attach(sink))
    }

    pub fn detach(&self, id: SessionId, subscriber: u64) -> Result<(), SessionError> {
        self.get(id)?.term.detach(subscriber);
        Ok(())
    }

    /// Drops every view, e.g. when the webview reloads.
    pub fn detach_all(&self) {
        for entry in self.entries() {
            entry.term.detach_all();
        }
    }

    pub fn ack(&self, id: SessionId, subscriber: u64, offset: u64) -> Result<(), SessionError> {
        self.get(id)?.term.ack(subscriber, offset);
        Ok(())
    }

    pub fn write(&self, id: SessionId, data: Vec<u8>) -> Result<(), SessionError> {
        self.get(id)?.term.write(data);
        Ok(())
    }

    pub fn resize(&self, id: SessionId, size: TermSize) -> Result<(), SessionError> {
        Ok(self.get(id)?.term.resize(size)?)
    }

    /// Starts stopping the session and returns immediately; the exit arrives as an event.
    pub fn stop(&self, id: SessionId) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        if entry.begin_stop() {
            self.inner.publish();
            thread::spawn(move || escalate_stop(&entry.term, true));
        }
        Ok(())
    }

    /// Stops the session if needed, then removes it.
    pub fn close(&self, id: SessionId) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        let inner = self.inner.clone();
        if entry.term.has_exited() {
            inner.remove(id);
            return Ok(());
        }
        let stopping = entry.begin_stop();
        self.inner.publish();
        thread::spawn(move || {
            if stopping {
                escalate_stop(&entry.term, true);
            }
            entry.term.wait_child_exit(KILL_GRACE);
            inner.remove(id);
        });
        Ok(())
    }

    /// Stops every session (console close, then kill) and forgets them. Blocks up to
    /// `CLOSE_GRACE` plus a little; meant for quitting the app.
    pub fn shutdown(&self) {
        let entries: Vec<_> = std::mem::take(&mut *lock(&self.inner.sessions))
            .into_values()
            .collect();
        let stoppers: Vec<_> = entries
            .iter()
            .filter(|e| e.begin_stop() || !e.term.has_exited())
            .map(|e| {
                let entry = e.clone();
                thread::spawn(move || escalate_stop(&entry.term, false))
            })
            .collect();
        for stopper in stoppers {
            let _ = stopper.join();
        }
        // Dropping the sessions kills anything left.
    }

    fn get(&self, id: SessionId) -> Result<Arc<Entry>, SessionError> {
        lock(&self.inner.sessions)
            .get(&id)
            .cloned()
            .ok_or(SessionError::NotFound(id))
    }

    fn entries(&self) -> Vec<Arc<Entry>> {
        lock(&self.inner.sessions).values().cloned().collect()
    }
}

impl Inner {
    fn list(&self) -> Vec<SessionInfo> {
        lock(&self.sessions)
            .values()
            .map(|e| e.snapshot())
            .collect()
    }

    pub(super) fn publish(&self) {
        // Snapshot and delivery must stay ordered across concurrent exits.
        let _publishing = lock(&self.publish_lock);
        self.events.sessions_changed(self.list());
    }

    fn remove(&self, id: SessionId) {
        let removed = lock(&self.sessions).remove(&id);
        if removed.is_some() {
            tracing::info!(session = id, "session closed");
            self.publish();
        }
    }
}

impl Entry {
    fn snapshot(&self) -> SessionInfo {
        SessionInfo {
            title: lock(&self.title).clone(),
            status: *lock(&self.status),
            ..self.info.clone()
        }
    }

    /// Moves a running session to `Stopping`. Returns false if it was already stopping or done.
    fn begin_stop(&self) -> bool {
        let mut status = lock(&self.status);
        if *status != SessionStatus::Running {
            return false;
        }
        *status = SessionStatus::Stopping;
        self.stop_requested.store(true, Ordering::SeqCst);
        true
    }
}

fn escalate_stop(term: &TerminalSession, interrupt_first: bool) {
    if interrupt_first {
        term.interrupt();
        if term.wait_child_exit(INTERRUPT_GRACE) {
            return;
        }
    }
    term.close_pty();
    if term.wait_child_exit(CLOSE_GRACE) {
        return;
    }
    tracing::info!("process ignored console close; terminating its tree");
    term.terminate_tree();
}

pub(super) fn resolve_cwd(cwd: &Path) -> Result<PathBuf, SessionError> {
    if cwd.as_os_str().is_empty() {
        return std::env::home_dir().ok_or(SessionError::NoHomeDir);
    }
    if !cwd.exists() {
        return Err(SessionError::MissingCwd(cwd.to_path_buf()));
    }
    if !cwd.is_dir() {
        return Err(SessionError::CwdNotDir(cwd.to_path_buf()));
    }
    Ok(cwd.to_path_buf())
}

fn default_title(program: &Path) -> String {
    program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.display().to_string())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_cwd_means_home() {
        assert_eq!(
            resolve_cwd(Path::new("")).unwrap(),
            std::env::home_dir().unwrap()
        );
    }

    #[test]
    fn cwd_must_be_an_existing_folder() {
        let missing = std::env::temp_dir().join("ao-definitely-missing-dir");
        assert!(matches!(
            resolve_cwd(&missing),
            Err(SessionError::MissingCwd(_))
        ));
        let file = std::env::current_exe().unwrap();
        assert!(matches!(
            resolve_cwd(&file),
            Err(SessionError::CwdNotDir(_))
        ));
    }

    #[test]
    fn default_title_is_program_stem() {
        assert_eq!(
            default_title(Path::new("C:/Program Files/nodejs/codex.cmd")),
            "codex"
        );
    }
}
