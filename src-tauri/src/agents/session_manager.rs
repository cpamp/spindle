//! Owns every running session: creation through a provider, I/O routing, stop escalation,
//! and status reporting. Sessions live in memory only; saved configuration lives in `store`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::providers::{
    HookCommand, LaunchRequest, OrganizerLaunch, ProviderError, ProviderRegistry,
};
use crate::domain::{
    AttentionReason, OrganizerState, ProviderId, ProviderInfo, SessionId, SessionInfo,
    SessionStatus, Usage,
};
use crate::notifications::activity::ActivityTracker;
use crate::notifications::bell::BellDetector;
use crate::notifications::hook::{ENDPOINT_VAR, SESSION_VAR};
use crate::notifications::turns::{TurnLog, TurnResult, TurnState};
use crate::notifications::{HookMessage, Notification, Raised, Tracker};
use crate::organizer::{self, Registry};
use crate::platform::{ipc, rpc};
use crate::storage::{StorageError, Store};
use crate::terminal::{
    AttachInfo, OutputObserver, OutputSink, PtyError, SpawnSpec, TermSize, TerminalSession,
};

/// Stop escalation (Spec §5): Ctrl+C, then close the console, then kill the tree.
const INTERRUPT_GRACE: Duration = Duration::from_millis(500);
const CLOSE_GRACE: Duration = Duration::from_millis(2500);
/// How long `close` waits for a killed tree to be reported before removing the session anyway.
const KILL_GRACE: Duration = Duration::from_secs(5);
/// How often quiet-after-activity and working/idle are checked.
const ATTENTION_TICK: Duration = Duration::from_secs(1);
/// Under the organizer's config folder.
const PROMPT_DIR: &str = "prompts";

pub trait SessionEvents: Send + Sync {
    fn sessions_changed(&self, sessions: Vec<SessionInfo>);

    /// An agent needs attention and isn't focused; notifications are enabled for it.
    fn notify(&self, _notification: Notification) {}

    /// An agent finished a turn, so files in its workspace may have changed.
    fn workspace_changed(&self, _workspace_id: String) {}

    /// The running Git action list changed; clients reload its current snapshot.
    fn git_operations_changed(&self) {}

    /// A reported conversation ID was persisted; clients reload saved agents.
    fn agent_session_changed(&self) {}

    /// Saved configuration changed other than through the UI (Organizer MCP); clients reload it.
    fn tree_changed(&self) {}
}

/// What the user is looking at (D39). An agent is focused only while the window is too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Focus {
    window: bool,
    agent: Option<String>,
}

impl Focus {
    fn is(&self, agent: &str) -> bool {
        self.window && self.agent.as_deref() == Some(agent)
    }
}

/// Provider hook routing, once enabled.
struct Hooks {
    listener: ipc::Listener,
    command: HookCommand,
}

/// The Organizer MCP endpoint and credentials, once enabled.
pub(crate) struct OrganizerRuntime {
    server: rpc::Server,
    pub(crate) registry: Arc<Registry>,
    launch: OrganizerLaunch,
}

/// A `SessionManager` that doesn't keep the app's state alive, for listeners the state owns.
#[derive(Clone)]
pub(crate) struct WeakManager(Weak<Inner>);

impl WeakManager {
    pub(crate) fn upgrade(&self) -> Option<SessionManager> {
        self.0.upgrade().map(|inner| SessionManager { inner })
    }
}

/// A slice of a session's output (`read_output`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputRead {
    /// Absolute offset of the first byte returned.
    pub from: u64,
    /// Where to continue: the offset just after the bytes returned.
    pub next: u64,
    /// The oldest offset the history still holds; output before it is gone.
    pub start: u64,
    /// The offset just after the newest output.
    pub end: u64,
    pub bytes: Vec<u8>,
}

/// Whether `deliver_prompt` typed the prompt, or why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Delivered,
    NotRunning,
    NeedsPermission,
    /// It asked the user a question mid-turn.
    AskingUser,
    UserTyping,
    Working,
    /// No provider event has confirmed it is at its prompt since it started or last got a prompt.
    NotReady,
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
    #[error(transparent)]
    Git(#[from] crate::git::GitError),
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

/// An attention signal waiting for its session to be registered.
type EarlySignal = (AttentionReason, Option<String>);

pub(super) struct Inner {
    /// Saved configuration. Never holds runtime state.
    pub(super) store: Store,
    /// Serializes configuration changes with agent starts, so a check like "no agent in this
    /// workspace is running" stays true until the change is written.
    pub(super) lifecycle: Mutex<()>,
    /// Work trees with a Git action running. They don't hold `lifecycle` while they run, so that a
    /// slow hook can't delay agent starts. Changed only with `lifecycle` held, except to release.
    pub(super) git_busy: Mutex<Vec<super::worktrees::RunningGit>>,
    /// Notified whenever an entry leaves `git_busy`, for actions waiting their turn.
    pub(super) git_released: Condvar,
    pub(super) sessions: Mutex<BTreeMap<SessionId, Arc<Entry>>>,
    /// Signals for sessions that are still being registered. A process can ring a bell the moment
    /// it spawns. Added to with `sessions` locked, so none can slip in after they're taken.
    starting: Mutex<HashMap<SessionId, Vec<EarlySignal>>>,
    publish_lock: Mutex<()>,
    /// Counts publications, so waiters (`wait_for`) wake on any session change.
    generation: Mutex<u64>,
    changed: Condvar,
    next_id: AtomicU64,
    pub(super) providers: ProviderRegistry,
    pub(super) events: Box<dyn SessionEvents>,
    pub(super) shutting_down: AtomicBool,
    focus: Mutex<Focus>,
    hooks: OnceLock<Hooks>,
    pub(crate) organizer: OnceLock<OrganizerRuntime>,
}

pub(super) struct Entry {
    pub(super) title: Mutex<String>,
    pub(super) info: SessionInfo,
    conversation: Mutex<Option<String>>,
    /// Shared with the exit callback, which may run before the entry is registered.
    status: Arc<Mutex<SessionStatus>>,
    stop_requested: Arc<AtomicBool>,
    /// Shared with the output observer, which may run before the entry is registered.
    attention: Arc<Mutex<Tracker>>,
    /// Working/idle (D66). Shared with the output observer like `attention`.
    activity: Arc<Mutex<ActivityTracker>>,
    /// From Claude Code's status line; replaced wholesale by each report.
    usage: Mutex<Option<Usage>>,
    /// Turn state and final messages, for the organizer (D70). Not focus-dependent.
    turns: Mutex<TurnLog>,
    /// Organizer MCP for this launch, if the agent had it enabled.
    pub(super) organizer: Mutex<Option<OrganizerState>>,
    /// When the user last typed into the terminal (not organizer prompts).
    last_user_input: Mutex<Option<Instant>>,
    term: TerminalSession,
}

impl SessionManager {
    pub fn new(providers: ProviderRegistry, store: Store, events: Box<dyn SessionEvents>) -> Self {
        let inner = Arc::new(Inner {
            store,
            lifecycle: Mutex::new(()),
            git_busy: Mutex::new(Vec::new()),
            git_released: Condvar::new(),
            shutting_down: AtomicBool::new(false),
            sessions: Mutex::new(BTreeMap::new()),
            starting: Mutex::new(HashMap::new()),
            publish_lock: Mutex::new(()),
            generation: Mutex::new(0),
            changed: Condvar::new(),
            next_id: AtomicU64::new(1),
            providers,
            events,
            focus: Mutex::new(Focus {
                window: true,
                agent: None,
            }),
            hooks: OnceLock::new(),
            organizer: OnceLock::new(),
        });
        let weak = Arc::downgrade(&inner);
        let _ = thread::Builder::new()
            .name("attention-ticker".into())
            .spawn(move || attention_ticker(weak));
        Self { inner }
    }

    /// Starts the local IPC listener and injects provider hooks into sessions started from now
    /// on. `program` is the app binary (the hook helper); `config_dir` holds hook config files.
    pub fn enable_attention_hooks(
        &self,
        program: PathBuf,
        config_dir: PathBuf,
    ) -> std::io::Result<()> {
        let weak = Arc::downgrade(&self.inner);
        let listener = ipc::Listener::start(Arc::new(move |message: Vec<u8>| {
            let Some(inner) = weak.upgrade() else { return };
            match serde_json::from_slice::<HookMessage>(&message) {
                Ok(m) => inner.handle_hook(m),
                Err(e) => tracing::debug!(error = %e, "ignoring malformed hook message"),
            }
        }))?;
        tracing::info!("attention hooks listening");
        let hooks = Hooks {
            listener,
            command: HookCommand {
                program,
                config_dir,
            },
        };
        self.inner
            .hooks
            .set(hooks)
            .map_err(|_| std::io::Error::other("attention hooks are already enabled"))
    }

    /// Starts the Organizer MCP endpoint. Agents with Organizer MCP enabled get the server from
    /// their next launch on; `program` is the app binary (the bridge), `config_dir` holds provider
    /// MCP configuration files (no secrets).
    pub fn enable_organizer(&self, program: PathBuf, config_dir: PathBuf) -> std::io::Result<()> {
        // Prompt files from earlier runs (D71) were read long ago.
        let _ = std::fs::remove_dir_all(config_dir.join(PROMPT_DIR));
        let registry = Arc::new(Registry::default());
        let weak = self.downgrade();
        let served = registry.clone();
        let server = rpc::Server::start(Arc::new(move |conn: &mut rpc::Conn| {
            organizer::protocol::serve(conn, &served, |caller, call| match weak.upgrade() {
                Some(manager) => organizer::service::dispatch(&manager, &caller, call),
                None => organizer::protocol::Reply::error("Spindle is shutting down."),
            });
        }))?;
        tracing::info!("organizer MCP listening");
        self.inner
            .organizer
            .set(OrganizerRuntime {
                server,
                registry,
                launch: OrganizerLaunch {
                    program,
                    config_dir,
                },
            })
            .map_err(|_| std::io::Error::other("Organizer MCP is already enabled"))
    }

    /// Where prompts too awkward for a command line are saved for the CLI to read.
    pub(super) fn prompt_dir(&self) -> PathBuf {
        match self.inner.organizer.get() {
            Some(organizer) => organizer.launch.config_dir.join(PROMPT_DIR),
            None => std::env::temp_dir().join("spindle-prompts"),
        }
    }

    /// Where the organizer bridge connects, once enabled.
    pub fn organizer_endpoint(&self) -> Option<String> {
        self.inner
            .organizer
            .get()
            .map(|o| o.server.endpoint().to_string())
    }

    pub(crate) fn organizer_registry(&self) -> Option<&Registry> {
        self.inner.organizer.get().map(|o| &*o.registry)
    }

    /// Tells clients to reload saved configuration that changed outside the UI.
    pub(crate) fn notify_tree_changed(&self) {
        self.inner.events.tree_changed();
    }

    pub(crate) fn downgrade(&self) -> WeakManager {
        WeakManager(Arc::downgrade(&self.inner))
    }

    /// Invalidates the agent's organizer credentials now and marks its running sessions revoked.
    pub(super) fn revoke_organizer(&self, agent_id: &str) {
        if let Some(organizer) = self.inner.organizer.get() {
            organizer.registry.revoke_agent(agent_id);
        }
        let mut changed = false;
        for entry in self.entries() {
            if entry.info.agent_id.as_deref() == Some(agent_id) {
                let mut state = lock(&entry.organizer);
                if *state == Some(OrganizerState::Active) {
                    *state = Some(OrganizerState::Revoked);
                    changed = true;
                }
            }
        }
        if changed {
            self.inner.publish();
        }
    }

    /// Where hook helpers connect, once enabled.
    pub fn attention_endpoint(&self) -> Option<String> {
        self.inner
            .hooks
            .get()
            .map(|h| h.listener.endpoint().to_string())
    }

    /// Records what the user is looking at. Focusing an agent clears its attention.
    pub fn set_focus(&self, window_focused: bool, agent_id: Option<String>) {
        let focus = Focus {
            window: window_focused,
            agent: agent_id,
        };
        *lock(&self.inner.focus) = focus.clone();
        let mut cleared = false;
        for entry in self.entries() {
            if entry.info.agent_id.as_deref().is_some_and(|a| focus.is(a)) {
                cleared |= lock(&entry.attention).clear();
            }
        }
        if cleared {
            self.inner.publish();
        }
    }

    pub fn create(&self, request: CreateSession) -> Result<SessionInfo, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        self.create_for_agent(request, None, None, false)
    }

    pub fn providers(&self) -> Vec<ProviderInfo> {
        self.inner.providers.all()
    }

    /// `resume` is a provider session ID to continue instead of starting fresh. `organizer`
    /// gives the session the Organizer MCP server, where the provider supports it.
    pub(super) fn create_for_agent(
        &self,
        request: CreateSession,
        agent_id: Option<String>,
        resume: Option<&str>,
        organizer: bool,
    ) -> Result<SessionInfo, SessionError> {
        let cwd = resolve_cwd(&request.launch.cwd)?;
        let prompted = request
            .launch
            .initial_prompt
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty());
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
        if let (Some(hooks), Some(_)) = (self.inner.hooks.get(), &agent_id) {
            let setup = provider.attention_setup(&hooks.command);
            spec.args.splice(0..0, setup.args);
            spec.env.extend(setup.env);
            if let Some(parent) = setup.path_prepend {
                let path = spec
                    .env
                    .iter()
                    .rev()
                    .find(|(key, _)| {
                        if cfg!(windows) {
                            key.eq_ignore_ascii_case("PATH")
                        } else {
                            key == "PATH"
                        }
                    })
                    .map(|(_, value)| std::ffi::OsString::from(value))
                    .or_else(|| std::env::var_os("PATH"))
                    .unwrap_or_default();
                let paths = std::iter::once(parent).chain(std::env::split_paths(&path));
                if let Ok(path) = std::env::join_paths(paths) {
                    spec.env.retain(|(key, _)| {
                        if cfg!(windows) {
                            !key.eq_ignore_ascii_case("PATH")
                        } else {
                            key != "PATH"
                        }
                    });
                    spec.env
                        .push(("PATH".into(), path.to_string_lossy().into_owned()));
                }
            }
            spec.env
                .push((ENDPOINT_VAR.into(), hooks.listener.endpoint().into()));
            spec.env.push((SESSION_VAR.into(), id.to_string()));
        }
        // Never inherited: only an MCP-enabled launch gets these, set below.
        spec.env.retain(|(key, _)| !organizer::is_reserved(key));
        let organizer_state = match (&agent_id, organizer) {
            (Some(agent), true) => Some(self.organizer_launch(provider, agent, id, &mut spec)),
            _ => None,
        };
        let attention = Arc::new(Mutex::new(Tracker::default()));
        let activity = Arc::new(Mutex::new(ActivityTracker::new(Instant::now())));
        let observer = agent_id.clone().map(|agent| {
            output_observer(
                Arc::downgrade(&self.inner),
                id,
                agent,
                attention.clone(),
                activity.clone(),
            )
        });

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
                    inner.revoke_session(id);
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
        lock(&self.inner.starting).insert(id, Vec::new());
        let term = TerminalSession::spawn(
            SpawnSpec {
                program: spec.program,
                args: spec.args,
                env: spec.env,
                cwd: spec.cwd,
                size: request.size,
                observer,
                env_remove: organizer::RESERVED_VARS.map(String::from).to_vec(),
            },
            on_exit,
        )
        .inspect_err(|_| {
            lock(&self.inner.starting).remove(&id);
            self.inner.revoke_session(id);
        })?;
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
            attention: None,
            activity: None,
            usage: None,
            turn: None,
            organizer: organizer_state,
            started_at_ms: now_ms(),
        };
        let entry = Arc::new(Entry {
            conversation: Mutex::new(info.provider_session_id.clone()),
            title: Mutex::new(info.title.clone()),
            info,
            status,
            stop_requested,
            attention,
            activity,
            usage: Mutex::new(None),
            turns: Mutex::new(TurnLog::new(prompted, now_ms())),
            organizer: Mutex::new(organizer_state),
            last_user_input: Mutex::new(None),
            term,
        });
        let info = entry.snapshot();
        let early = {
            let mut sessions = lock(&self.inner.sessions);
            sessions.insert(id, entry);
            lock(&self.inner.starting).remove(&id)
        };
        self.inner.publish();
        for (reason, message) in early.into_iter().flatten() {
            self.inner.raise(id, reason, message);
        }
        Ok(info)
    }

    /// Adds the organizer server to a launch: a fresh token, the provider's per-session MCP
    /// arguments, and the endpoint and token in the environment. Never fails the launch.
    fn organizer_launch(
        &self,
        provider: &dyn super::providers::Provider,
        agent_id: &str,
        session: SessionId,
        spec: &mut super::providers::LaunchSpec,
    ) -> OrganizerState {
        let Some(runtime) = self.inner.organizer.get() else {
            return OrganizerState::Unavailable;
        };
        let Some(setup) = provider.organizer_setup(&runtime.launch) else {
            return OrganizerState::Unsupported;
        };
        let token = runtime.registry.issue(agent_id, session);
        spec.args.splice(0..0, setup.args);
        spec.env.push((
            organizer::ENDPOINT_VAR.into(),
            runtime.server.endpoint().into(),
        ));
        spec.env
            .push((organizer::TOKEN_VAR.into(), token.expose().into()));
        tracing::info!(session, "organizer MCP enabled for this launch");
        OrganizerState::Active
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

    /// The user's input (typing, pastes, terminal replies).
    pub fn write(&self, id: SessionId, data: Vec<u8>) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        let now = Instant::now();
        lock(&entry.activity).input(now);
        *lock(&entry.last_user_input) = Some(now);
        entry.term.write(data);
        Ok(())
    }

    /// Types `prompt` into the session as one bracketed paste plus Enter, but only while it is
    /// running, confirmed idle at its prompt, not asking for permission, and the user hasn't just
    /// typed. Never queues.
    pub fn deliver_prompt(&self, id: SessionId, prompt: &str) -> Result<Delivery, SessionError> {
        let entry = self.get(id)?;
        if *lock(&entry.status) != SessionStatus::Running {
            return Ok(Delivery::NotRunning);
        }
        let now = Instant::now();
        if lock(&entry.last_user_input)
            .is_some_and(|t| now.saturating_duration_since(t) < organizer::limits::USER_INPUT_QUIET)
        {
            return Ok(Delivery::UserTyping);
        }
        {
            // Held from the check to the write, so two deliveries can't both pass.
            let mut turns = lock(&entry.turns);
            match turns.state() {
                TurnState::WaitingPermission => return Ok(Delivery::NeedsPermission),
                TurnState::WaitingInput => return Ok(Delivery::AskingUser),
                TurnState::Working => return Ok(Delivery::Working),
                _ if !turns.ready_for_prompt() => return Ok(Delivery::NotReady),
                _ => {}
            }
            lock(&entry.activity).input(now);
            turns.prompt_sent(now_ms());
            entry.term.write(organizer::text::paste_and_submit(prompt));
        }
        self.inner.publish();
        Ok(Delivery::Delivered)
    }

    /// The newest `count` final messages of the session's finished turns, oldest first.
    pub fn turn_results(
        &self,
        id: SessionId,
        count: usize,
    ) -> Result<Vec<TurnResult>, SessionError> {
        Ok(lock(&self.get(id)?.turns).results(count))
    }

    /// Blocks until `done` holds for the current sessions or `timeout` passes; returns the last
    /// sessions it saw and whether `done` held. Wakes on every published change.
    pub fn wait_for(
        &self,
        timeout: Duration,
        done: impl Fn(&[SessionInfo]) -> bool,
    ) -> (Vec<SessionInfo>, bool) {
        let deadline = Instant::now() + timeout;
        loop {
            let generation = *lock(&self.inner.generation);
            let sessions = self.list();
            if done(&sessions) {
                return (sessions, true);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return (sessions, false);
            }
            let guard = lock(&self.inner.generation);
            // Re-checked under the lock: a change between the snapshot and here isn't missed.
            if *guard == generation {
                let _ = self
                    .inner
                    .changed
                    .wait_timeout(guard, left)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// Up to `max` bytes of the session's output history from `from`, or the newest `max` bytes.
    pub fn read_output(
        &self,
        id: SessionId,
        from: Option<u64>,
        max: usize,
    ) -> Result<OutputRead, SessionError> {
        let (start, end, bytes, from) = self.get(id)?.term.read_output(from, max);
        Ok(OutputRead {
            next: from + bytes.len() as u64,
            from,
            start,
            end,
            bytes,
        })
    }

    /// A resize makes the CLI redraw; like typing, that output isn't the agent working.
    pub fn resize(&self, id: SessionId, size: TermSize) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        lock(&entry.activity).input(Instant::now());
        Ok(entry.term.resize(size)?)
    }

    /// Starts stopping the session and returns immediately; the exit arrives as an event.
    pub fn stop(&self, id: SessionId) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        self.inner.revoke_session(id);
        if entry.begin_stop() {
            self.inner.publish();
            thread::spawn(move || escalate_stop(&entry.term, true));
        }
        Ok(())
    }

    /// Stops the session if needed, then removes it.
    pub fn close(&self, id: SessionId) -> Result<(), SessionError> {
        let entry = self.get(id)?;
        self.inner.revoke_session(id);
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

    /// Cancels Git actions and waits for cleanup, then stops every session (console close,
    /// then kill) and forgets them. Meant for quitting the app.
    pub fn shutdown(&self) {
        {
            let _lifecycle = lock(&self.inner.lifecycle);
            self.inner.shutting_down.store(true, Ordering::SeqCst);
            if let Some(organizer) = self.inner.organizer.get() {
                organizer.registry.revoke_all();
            }
            for operation in lock(&self.inner.git_busy).iter() {
                operation.cancellation.store(true, Ordering::SeqCst);
            }
        }
        // The runner kills and reaps the whole tree before releasing its busy guard.
        while !lock(&self.inner.git_busy).is_empty() {
            thread::sleep(Duration::from_millis(20));
        }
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

    fn revoke_session(&self, id: SessionId) {
        if let Some(organizer) = self.organizer.get() {
            organizer.registry.revoke_session(id);
        }
    }

    pub(super) fn publish(&self) {
        // Snapshot and delivery must stay ordered across concurrent exits.
        let _publishing = lock(&self.publish_lock);
        self.events.sessions_changed(self.list());
        *lock(&self.generation) += 1;
        self.changed.notify_all();
    }

    fn is_focused(&self, agent: &str) -> bool {
        lock(&self.focus).is(agent)
    }

    /// A hook event or fallback signal for a session (D37).
    fn raise(&self, id: SessionId, reason: AttentionReason, message: Option<String>) {
        let entry = {
            let sessions = lock(&self.sessions);
            let Some(entry) = sessions.get(&id).cloned() else {
                if let Some(early) = lock(&self.starting).get_mut(&id) {
                    early.push((reason, message));
                }
                return;
            };
            entry
        };
        let Some(agent) = entry.info.agent_id.as_deref() else {
            return;
        };
        // Before the focus filter below: a Changes pane sits beside the focused agent's terminal.
        if reason == AttentionReason::TurnComplete {
            self.report_workspace_changed(agent);
        }
        if *lock(&entry.status) != SessionStatus::Running {
            return;
        }
        let settings = match self.store.settings() {
            Ok(settings) => settings.notifications,
            Err(e) => {
                tracing::warn!(error = %e, "reading notification settings failed");
                return;
            }
        };
        if reason == AttentionReason::Bell && !settings.bell {
            return;
        }
        let focused = self.is_focused(agent);
        let raised = lock(&entry.attention).raise(
            reason,
            message.clone(),
            focused,
            Instant::now(),
            now_ms(),
        );
        self.after_raise(&entry, raised, settings.enabled);
    }

    fn handle_hook(&self, hook: HookMessage) {
        // Starts persist their launch-known ID under this lock. Waiting here also handles hooks
        // emitted immediately on spawn, before the runtime entry exists.
        let _lifecycle = lock(&self.lifecycle);
        let entry = lock(&self.sessions).get(&hook.session).cloned();
        let Some(entry) = entry else { return };
        if *lock(&entry.status) != SessionStatus::Running {
            return;
        }
        let Some(agent) = entry.info.agent_id.as_deref() else {
            return;
        };
        if entry.info.provider != ProviderId::Custom && hook.provider != entry.info.provider {
            return;
        }
        if hook.provider == entry.info.provider
            && let Some(id) = hook
                .event
                .provider_session_id
                .as_deref()
                .filter(|id| uuid::Uuid::parse_str(id).is_ok())
        {
            let mut conversation = lock(&entry.conversation);
            // Codex internal scratch runs can inherit notify and report unsaved UUIDs.
            // Completion events may describe the known conversation, but cannot identify a
            // different main conversation. Only a transcript-backed SessionStart may do that.
            if !hook.event.session_start && conversation.as_deref().is_some_and(|known| known != id)
            {
                return;
            }
            if hook.event.session_start && conversation.as_deref() != Some(id) {
                match self.store.set_agent_session_id(agent, Some(id)) {
                    Ok(true) => {
                        *conversation = Some(id.into());
                        drop(conversation);
                        if hook.event.session_start {
                            lock(&entry.attention).clear();
                        }
                        self.events.agent_session_changed();
                        self.publish();
                    }
                    Ok(false) => return,
                    Err(e) => tracing::warn!(error = %e, "saving reported conversation failed"),
                }
            }
        }
        if let Some(usage) = hook.event.usage {
            // The status line re-runs on every message; publish only what changed.
            let changed = lock(&entry.usage).replace(usage) != Some(usage);
            if changed {
                self.publish();
            }
            return;
        }
        let turn_changed = {
            let mut turns = lock(&entry.turns);
            let now = now_ms();
            let mut changed = false;
            if hook.event.session_start {
                changed |= turns.session_started(now);
            }
            if hook.event.turn_started {
                changed |= turns.turn_started(now);
            }
            changed |= match hook.event.reason {
                Some(AttentionReason::TurnComplete) => {
                    turns.turn_finished(hook.event.last_message.clone(), now)
                }
                Some(AttentionReason::Permission) => {
                    turns.waiting_permission(hook.event.message.clone(), now)
                }
                Some(AttentionReason::Input) if hook.event.at_prompt => turns.at_prompt(now),
                Some(AttentionReason::Input) => {
                    turns.waiting_input(hook.event.message.clone(), now)
                }
                _ => false,
            };
            changed
        };
        if turn_changed {
            self.publish();
        }
        let activity_changed = {
            let mut activity = lock(&entry.activity);
            let started = hook.event.turn_started && activity.turn_started(Instant::now());
            let finished = hook.event.reason == Some(AttentionReason::TurnComplete)
                && activity.turn_finished();
            started || finished
        };
        if activity_changed {
            self.publish();
        }
        if let Some(reason) = hook.event.reason {
            self.raise(hook.session, reason, hook.event.message);
        }
    }

    fn report_workspace_changed(&self, agent_id: &str) {
        match self.store.agent(agent_id) {
            Ok(Some(agent)) => self.events.workspace_changed(agent.workspace_id),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "reading agent for workspace change failed"),
        }
    }

    fn after_raise(&self, entry: &Entry, raised: Raised, notifications: bool) {
        let Raised::Changed { notify } = raised else {
            return;
        };
        tracing::info!(session = entry.info.id, "session needs attention");
        self.publish();
        if notify && notifications {
            self.notify(entry);
        }
    }

    fn notify(&self, entry: &Entry) {
        let Some(agent_id) = entry.info.agent_id.as_deref() else {
            return;
        };
        let Some(attention) = lock(&entry.attention).current().cloned() else {
            return;
        };
        match self.store.agent(agent_id) {
            Ok(Some(agent)) if agent.notifications_enabled => self.events.notify(Notification {
                agent_id: agent.id,
                title: agent.name,
                body: Notification::body_for(attention.reason, attention.message.as_deref()),
            }),
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "reading agent for notification failed"),
        }
    }

    /// Updates working/idle, and raises `Quiet` for sessions whose unfocused output has gone
    /// silent.
    fn tick(&self) {
        let entries: Vec<_> = lock(&self.sessions).values().cloned().collect();
        if entries.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut activity_changed = false;
        for entry in &entries {
            if entry.info.agent_id.is_some() && *lock(&entry.status) == SessionStatus::Running {
                let mut activity = lock(&entry.activity);
                if activity.tick(now) {
                    activity_changed = true;
                    if let Some(current) = activity.current() {
                        lock(&entry.turns).inferred(current, now_ms());
                    }
                }
            }
        }
        if activity_changed {
            self.publish();
        }
        let Ok(settings) = self.store.settings().map(|s| s.notifications) else {
            return;
        };
        for entry in entries {
            let Some(agent) = entry.info.agent_id.as_deref() else {
                continue;
            };
            if *lock(&entry.status) != SessionStatus::Running {
                continue;
            }
            let focused = self.is_focused(agent);
            let raised = lock(&entry.attention).tick(
                focused,
                settings.quiet_after(),
                Instant::now(),
                now_ms(),
            );
            self.after_raise(&entry, raised, settings.enabled);
        }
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
        let status = *lock(&self.status);
        SessionInfo {
            provider_session_id: lock(&self.conversation).clone(),
            title: lock(&self.title).clone(),
            status,
            // Stopping and exited are shown as such; attention applies to running sessions.
            attention: (status == SessionStatus::Running)
                .then(|| lock(&self.attention).current().cloned())
                .flatten(),
            activity: (status == SessionStatus::Running)
                .then(|| lock(&self.activity).current())
                .flatten(),
            usage: (status == SessionStatus::Running)
                .then(|| *lock(&self.usage))
                .flatten(),
            organizer: (status == SessionStatus::Running)
                .then(|| *lock(&self.organizer))
                .flatten(),
            turn: self
                .info
                .agent_id
                .is_some()
                .then(|| lock(&self.turns).summary()),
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

/// Counts output for quiet detection, times it for working/idle and finds bells (D38, D66).
/// Runs on the PTY reader thread.
fn output_observer(
    inner: Weak<Inner>,
    id: SessionId,
    agent: String,
    attention: Arc<Mutex<Tracker>>,
    activity: Arc<Mutex<ActivityTracker>>,
) -> OutputObserver {
    let mut bells = BellDetector::default();
    Box::new(move |data: &[u8]| {
        let Some(inner) = inner.upgrade() else { return };
        let focused = inner.is_focused(&agent);
        let now = Instant::now();
        lock(&attention).output(data.len(), focused, now);
        lock(&activity).output(now);
        if bells.feed(data) > 0 {
            inner.raise(id, AttentionReason::Bell, None);
        }
    })
}

fn attention_ticker(inner: Weak<Inner>) {
    loop {
        thread::sleep(ATTENTION_TICK);
        match inner.upgrade() {
            Some(inner) => inner.tick(),
            None => return,
        }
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
