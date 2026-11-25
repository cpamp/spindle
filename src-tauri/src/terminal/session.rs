//! One PTY + child process and the threads that service it.
//!
//! Threads per session:
//! - reader: drains PTY output into the scrollback ring (never blocks on the UI),
//! - writer: feeds queued input to the PTY (a full input pipe never blocks a caller),
//! - flusher: sends ring contents to attached views as frames, gated by acks,
//! - waiter: waits for the child to exit, then cleans up the tree and the PTY.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};

use super::frame;
use super::scrollback::Scrollback;
use super::startup::{self, StartupQueryFilter};
use crate::platform::console;
use crate::platform::exe::{self, ExeError};
use crate::platform::process_tree::ProcessTree;

pub const SCROLLBACK_BYTES: usize = 2 * 1024 * 1024;
const FRAME_MAX: usize = 64 * 1024;
/// Maximum bytes sent to a view but not yet acknowledged.
const ACK_WINDOW: u64 = 1024 * 1024;
const FLUSH_INTERVAL: Duration = Duration::from_millis(16);
const READ_BUF: usize = 64 * 1024;
/// After the child exits, wait for output to go quiet this long (up to `EXIT_DRAIN_MAX`) so
/// ConPTY can deliver the last frame before the pseudoconsole is closed.
const EXIT_DRAIN_IDLE: Duration = Duration::from_millis(50);
const EXIT_DRAIN_MAX: Duration = Duration::from_millis(500);
const READER_EOF_TIMEOUT: Duration = Duration::from_secs(2);
/// ConPTY takes sizes as i16.
const MAX_DIMENSION: u16 = i16::MAX as u16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct TermSize {
    pub cols: u16,
    pub rows: u16,
}

impl TermSize {
    fn to_pty(self) -> PtySize {
        PtySize {
            cols: self.cols.clamp(1, MAX_DIMENSION),
            rows: self.rows.clamp(1, MAX_DIMENSION),
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

pub struct SpawnSpec {
    /// Resolved executable. Batch files are wrapped in cmd.exe here.
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub size: TermSize,
    /// Sees every output chunk on the reader thread (attention fallbacks); must be quick.
    pub observer: Option<OutputObserver>,
    /// Inherited variables the child must not get, unless `env` sets them.
    pub env_remove: Vec<String>,
}

pub type OutputObserver = Box<dyn FnMut(&[u8]) + Send>;

/// Receives output frames for one attached view. Returns false once the view is gone.
pub trait OutputSink: Send + Sync {
    fn send(&self, frame: Vec<u8>) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachInfo {
    pub subscriber: u64,
    /// Output below this offset is history being replayed.
    pub replay_end: u64,
}

pub type ExitCallback = Box<dyn FnOnce(Option<u32>) + Send>;

#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error(transparent)]
    Launch(#[from] ExeError),
    #[error("Couldn't open a terminal: {0}")]
    Open(String),
    #[error("Couldn't start '{}': {reason}", program.display())]
    Spawn { program: PathBuf, reason: String },
    #[error("Couldn't set up process tracking: {0}")]
    ProcessTree(io::Error),
    #[error("Couldn't start a session thread: {0}")]
    Thread(io::Error),
    #[error("Couldn't resize the terminal: {0}")]
    Resize(String),
}

pub struct TerminalSession {
    pid: Option<u32>,
    shared: Arc<Shared>,
    control: Arc<Mutex<Control>>,
    tree: Arc<ProcessTree>,
}

struct Control {
    master: Option<Box<dyn MasterPty + Send>>,
    input: Option<mpsc::Sender<Vec<u8>>>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    ring: Scrollback,
    subscribers: Vec<Subscriber>,
    next_subscriber: u64,
    last_output: Instant,
    reader_done: bool,
    /// Set as soon as the main child process has exited (`Some(code)`).
    child_exit: Option<Option<u32>>,
    /// The session was dropped; the flusher stops.
    closed: bool,
}

struct Subscriber {
    id: u64,
    sink: Arc<dyn OutputSink>,
    sent: u64,
    acked: u64,
}

type FrameBatch = Vec<(u64, Arc<dyn OutputSink>, Vec<Vec<u8>>)>;

impl TerminalSession {
    pub fn spawn(spec: SpawnSpec, on_exit: ExitCallback) -> Result<Self, PtyError> {
        // The child's PATH, which may differ from ours, finds `node` for npm shims.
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
            .or_else(|| std::env::var_os("PATH"));
        let launch =
            exe::launch_command(&spec.program, &spec.args, &exe::comspec(), path.as_deref())?;
        console::ensure_children_receive_ctrl_c();
        let open_err = |e| PtyError::Open(describe(e));

        let pair = native_pty_system()
            .openpty(spec.size.to_pty())
            .map_err(open_err)?;

        let mut cmd = CommandBuilder::new(&launch.program);
        cmd.args(&launch.args);
        cmd.cwd(&spec.cwd);
        cmd.env("COLORTERM", "truecolor");
        if cfg!(unix) {
            cmd.env("TERM", "xterm-256color");
        }
        for key in &spec.env_remove {
            cmd.env_remove(key);
        }
        for (key, value) in spec.env.iter().chain(&launch.env) {
            cmd.env(key, value);
        }

        let tree = Arc::new(ProcessTree::new().map_err(PtyError::ProcessTree)?);
        let child = pair.slave.spawn_command(cmd).map_err(|e| PtyError::Spawn {
            program: spec.program.clone(),
            reason: describe(e),
        })?;
        // The pseudoconsole closes only once both halves are dropped.
        drop(pair.slave);
        if let Err(e) = tree.adopt(&*child) {
            let mut child = child;
            let _ = child.kill();
            return Err(PtyError::ProcessTree(e));
        }

        let pid = child.process_id();
        let reader = pair.master.try_clone_reader().map_err(open_err)?;
        let writer = pair.master.take_writer().map_err(open_err)?;
        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();

        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                ring: Scrollback::new(SCROLLBACK_BYTES),
                subscribers: Vec::new(),
                next_subscriber: 1,
                last_output: Instant::now(),
                reader_done: false,
                child_exit: None,
                closed: false,
            }),
            changed: Condvar::new(),
        });
        let control = Arc::new(Mutex::new(Control {
            master: Some(pair.master),
            input: Some(input_tx.clone()),
        }));
        let session = Self {
            pid,
            shared: shared.clone(),
            control: control.clone(),
            tree: tree.clone(),
        };

        spawn_thread("pty-writer", move || write_loop(writer, input_rx))?;
        let reader_shared = shared.clone();
        let observer = spec.observer;
        spawn_thread("pty-reader", move || {
            read_loop(reader, reader_shared, input_tx, observer);
        })?;
        let flusher_shared = shared.clone();
        spawn_thread("pty-flusher", move || flush_loop(flusher_shared))?;
        spawn_thread("pty-waiter", move || {
            wait_loop(child, shared, control, tree, on_exit);
        })?;

        Ok(session)
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    pub fn attach(&self, sink: Arc<dyn OutputSink>) -> AttachInfo {
        let mut state = self.shared.lock();
        let id = state.next_subscriber;
        state.next_subscriber += 1;
        let start = state.ring.start();
        state.subscribers.push(Subscriber {
            id,
            sink,
            sent: start,
            acked: start,
        });
        let info = AttachInfo {
            subscriber: id,
            replay_end: state.ring.end(),
        };
        drop(state);
        self.shared.changed.notify_all();
        info
    }

    pub fn detach(&self, subscriber: u64) {
        self.shared
            .lock()
            .subscribers
            .retain(|s| s.id != subscriber);
    }

    pub fn detach_all(&self) {
        self.shared.lock().subscribers.clear();
    }

    pub fn ack(&self, subscriber: u64, offset: u64) {
        let mut state = self.shared.lock();
        if let Some(sub) = state.subscribers.iter_mut().find(|s| s.id == subscriber) {
            sub.acked = sub.acked.max(offset.min(sub.sent));
        }
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Up to `max` bytes of history from `from` (clamped to what the ring holds), or the newest
    /// `max` bytes. Returns the ring's start and end, the bytes, and the offset they start at.
    pub fn read_output(&self, from: Option<u64>, max: usize) -> (u64, u64, Vec<u8>, u64) {
        let state = self.shared.lock();
        let (start, end) = (state.ring.start(), state.ring.end());
        let from = from
            .unwrap_or_else(|| end.saturating_sub(max as u64))
            .clamp(start, end);
        (start, end, state.ring.read(from, max), from)
    }

    /// Queues input for the process. Input after the PTY has closed is dropped.
    pub fn write(&self, data: Vec<u8>) {
        if let Some(input) = &lock(&self.control).input {
            let _ = input.send(data);
        }
    }

    pub fn resize(&self, size: TermSize) -> Result<(), PtyError> {
        match &lock(&self.control).master {
            Some(master) => master
                .resize(size.to_pty())
                .map_err(|e| PtyError::Resize(describe(e))),
            None => Ok(()),
        }
    }

    /// Sends Ctrl+C.
    pub fn interrupt(&self) {
        self.write(vec![0x03]);
    }

    /// Closes the pseudoconsole. On Windows this sends `CTRL_CLOSE_EVENT` to console clients.
    pub fn close_pty(&self) {
        close_pty(&self.control);
    }

    pub fn terminate_tree(&self) {
        if let Err(e) = self.tree.terminate() {
            tracing::warn!(error = %e, "terminating process tree failed");
        }
    }

    /// Waits up to `timeout` for the main child process to exit. Returns whether it has.
    pub fn wait_child_exit(&self, timeout: Duration) -> bool {
        let state = self.shared.lock();
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, timeout, |s| s.child_exit.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        state.child_exit.is_some()
    }

    pub fn has_exited(&self) -> bool {
        self.shared.lock().child_exit.is_some()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
        self.terminate_tree();
        self.close_pty();
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn append(&self, data: &[u8]) {
        let mut state = self.lock();
        state.ring.push(data);
        state.last_output = Instant::now();
        drop(state);
        self.changed.notify_all();
    }
}

impl State {
    fn has_pending_frames(&self) -> bool {
        let (start, end) = (self.ring.start(), self.ring.end());
        self.subscribers
            .iter()
            .any(|s| s.sent < start || (s.sent < end && s.sent - s.acked < ACK_WINDOW))
    }

    /// Builds the frames each subscriber may receive now and advances their cursors.
    fn take_frames(&mut self) -> FrameBatch {
        let (start, end) = (self.ring.start(), self.ring.end());
        let ring = &self.ring;
        let mut batch = Vec::new();
        for sub in &mut self.subscribers {
            let mut frames = Vec::new();
            if sub.sent < start {
                // Fell behind the ring: start over from what is still held.
                frames.push(frame::reset(end));
                sub.sent = start;
                sub.acked = start;
            }
            while sub.sent < end && sub.sent - sub.acked < ACK_WINDOW {
                let budget = (ACK_WINDOW - (sub.sent - sub.acked)).min(FRAME_MAX as u64);
                let chunk = ring.read(sub.sent, budget as usize);
                frames.push(frame::data(sub.sent, &chunk));
                sub.sent += chunk.len() as u64;
            }
            if !frames.is_empty() {
                batch.push((sub.id, sub.sink.clone(), frames));
            }
        }
        batch
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn spawn_thread(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), PtyError> {
    thread::Builder::new()
        .name(name.to_string())
        .spawn(f)
        .map(drop)
        .map_err(PtyError::Thread)
}

fn close_pty(control: &Mutex<Control>) {
    let (master, input) = {
        let mut control = lock(control);
        (control.master.take(), control.input.take())
    };
    drop(input);
    if let Some(master) = master {
        // ClosePseudoConsole can block until the console host exits; keep callers responsive.
        let _ = thread::Builder::new()
            .name("pty-close".into())
            .spawn(move || drop(master));
    }
}

fn write_loop(mut writer: Box<dyn Write + Send>, input: mpsc::Receiver<Vec<u8>>) {
    for chunk in input {
        if writer
            .write_all(&chunk)
            .and_then(|()| writer.flush())
            .is_err()
        {
            break;
        }
    }
}

fn read_loop(
    mut reader: Box<dyn Read + Send>,
    shared: Arc<Shared>,
    reply: mpsc::Sender<Vec<u8>>,
    mut observer: Option<OutputObserver>,
) {
    let mut append = |data: &[u8]| {
        shared.append(data);
        if let Some(observe) = &mut observer {
            observe(data);
        }
    };
    let mut reply = Some(reply);
    let mut filter = StartupQueryFilter::new(cfg!(windows));
    let mut buf = vec![0u8; READ_BUF];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if !filter.is_active() {
            append(&buf[..n]);
            continue;
        }
        let filtered = filter.filter(&buf[..n]);
        if filtered.reply
            && let Some(tx) = &reply
        {
            let _ = tx.send(startup::REPLY.to_vec());
        }
        if !filter.is_active() {
            // Don't keep the writer alive just for a reply we'll never send.
            reply = None;
        }
        if !filtered.output.is_empty() {
            append(&filtered.output);
        }
    }
    shared.lock().reader_done = true;
    shared.changed.notify_all();
}

fn flush_loop(shared: Arc<Shared>) {
    loop {
        let batch = {
            let mut state = shared.lock();
            while !state.closed && !state.has_pending_frames() {
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.closed {
                return;
            }
            state.take_frames()
        };
        let gone: Vec<u64> = batch
            .into_iter()
            .filter_map(|(id, sink, frames)| {
                frames
                    .into_iter()
                    .any(|frame| !sink.send(frame))
                    .then_some(id)
            })
            .collect();
        if !gone.is_empty() {
            shared.lock().subscribers.retain(|s| !gone.contains(&s.id));
        }
        thread::sleep(FLUSH_INTERVAL);
    }
}

fn wait_loop(
    mut child: Box<dyn Child + Send + Sync>,
    shared: Arc<Shared>,
    control: Arc<Mutex<Control>>,
    tree: Arc<ProcessTree>,
    on_exit: ExitCallback,
) {
    let code = child.wait().ok().map(|status| status.exit_code());
    shared.lock().child_exit = Some(code);
    shared.changed.notify_all();

    let started = Instant::now();
    loop {
        let idle = shared.lock().last_output.elapsed();
        let waited = started.elapsed();
        if idle >= EXIT_DRAIN_IDLE || waited >= EXIT_DRAIN_MAX {
            break;
        }
        thread::sleep((EXIT_DRAIN_IDLE - idle).min(EXIT_DRAIN_MAX - waited));
    }

    // The session owns everything it started: take down leftover descendants.
    if let Err(e) = tree.terminate() {
        tracing::debug!(error = %e, "terminating leftover processes failed");
    }
    close_pty(&control);
    {
        let state = shared.lock();
        let _ = shared
            .changed
            .wait_timeout_while(state, READER_EOF_TIMEOUT, |s| !s.reader_done);
    }
    shared.append(exit_banner(code).as_bytes());
    on_exit(code);
}

fn exit_banner(code: Option<u32>) -> String {
    let what = match code {
        // NTSTATUS-style codes read better in hex.
        Some(code) if code > 0xFFFF => format!("exited with code {code} (0x{code:08X})"),
        Some(code) => format!("exited with code {code}"),
        None => "exited".to_string(),
    };
    format!("\r\n\x1b[0m\x1b[2m[process {what}]\x1b[0m\r\n")
}

/// portable-pty errors are `anyhow::Error`; `{:#}` keeps their context chain.
fn describe(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_banner_formats_codes() {
        assert!(exit_banner(Some(0)).contains("[process exited with code 0]"));
        assert!(exit_banner(Some(0xC000013A)).contains("(0xC000013A)"));
        assert!(exit_banner(None).contains("[process exited]"));
    }

    struct NullSink;
    impl OutputSink for NullSink {
        fn send(&self, _frame: Vec<u8>) -> bool {
            true
        }
    }

    fn state_with(bytes: usize) -> State {
        let mut ring = Scrollback::new(SCROLLBACK_BYTES);
        ring.push(&vec![b'x'; bytes]);
        State {
            ring,
            subscribers: vec![Subscriber {
                id: 1,
                sink: Arc::new(NullSink),
                sent: 0,
                acked: 0,
            }],
            next_subscriber: 2,
            last_output: Instant::now(),
            reader_done: false,
            child_exit: None,
            closed: false,
        }
    }

    #[test]
    fn frames_respect_frame_size_and_ack_window() {
        let mut state = state_with(3 * ACK_WINDOW as usize / 2);
        let batch = state.take_frames();
        let frames = &batch[0].2;
        assert!(
            frames
                .iter()
                .all(|f| f.len() <= frame::HEADER_LEN + FRAME_MAX)
        );
        let sent: usize = frames.iter().map(|f| f.len() - frame::HEADER_LEN).sum();
        assert_eq!(sent as u64, ACK_WINDOW);
        assert!(!state.has_pending_frames(), "window is full until an ack");

        state.subscribers[0].acked = ACK_WINDOW;
        assert!(state.has_pending_frames());
        let batch = state.take_frames();
        let sent: usize = batch[0].2.iter().map(|f| f.len() - frame::HEADER_LEN).sum();
        assert_eq!(sent as u64, ACK_WINDOW / 2);
    }

    #[test]
    fn subscriber_behind_ring_gets_reset() {
        let mut state = state_with(10);
        state.ring = Scrollback::new(8);
        state.ring.push(b"0123456789abcdef");
        let batch = state.take_frames();
        let frames = &batch[0].2;
        assert_eq!(frames[0], frame::reset(16));
        assert_eq!(frames[1], frame::data(8, b"89abcdef"));
    }
}
