//! Local one-message-per-connection IPC: a named pipe on Windows, a Unix socket elsewhere.
//!
//! A client connects, writes one message and closes. The listener hands each message to a
//! handler. Used by the attention hook helper (decisions D35).

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Larger messages are dropped.
/// Hook messages can carry an agent's final message (up to 256 KiB, JSON-escaped).
pub const MAX_MESSAGE: usize = 2 * 1024 * 1024;
/// How long a client keeps retrying a busy or not-yet-created endpoint.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

pub type Handler = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// Accepts connections until dropped.
pub struct Listener {
    endpoint: String,
    stopping: Arc<AtomicBool>,
}

impl Listener {
    /// Listens on a fresh endpoint unique to this process and call.
    pub fn start(handler: Handler) -> io::Result<Self> {
        let endpoint = new_endpoint();
        let stopping = Arc::new(AtomicBool::new(false));
        let first = imp::bind(&endpoint)?;
        let (name, stop) = (endpoint.clone(), stopping.clone());
        thread::Builder::new()
            .name("ipc-listener".into())
            .spawn(move || imp::accept_loop(first, &name, &stop, handler))?;
        Ok(Self { endpoint, stopping })
    }

    /// What clients pass to [`send`].
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Wake the blocked accept so the thread sees the flag.
        let _ = send(&self.endpoint, b"");
        imp::cleanup(&self.endpoint);
    }
}

/// Sends one message, retrying briefly while the endpoint is busy.
pub fn send(endpoint: &str, message: &[u8]) -> io::Result<()> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        match imp::connect(endpoint) {
            Ok(mut stream) => return io::Write::write_all(&mut stream, message),
            Err(e) if imp::is_busy(&e) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn new_endpoint() -> String {
    let unique = format!("{}-{}", std::process::id(), uuid::Uuid::new_v4().simple());
    if cfg!(windows) {
        format!(r"\\.\pipe\agent-organizer-{unique}")
    } else {
        // Socket paths are limited to ~100 bytes; keep it short.
        std::env::temp_dir()
            .join(format!("ao-{}.sock", &unique[..unique.len().min(24)]))
            .to_string_lossy()
            .into_owned()
    }
}

fn handle(stream: impl Read + Send + 'static, handler: Handler) {
    let _ = thread::Builder::new()
        .name("ipc-client".into())
        .spawn(move || {
            let mut message = Vec::new();
            match stream
                .take(MAX_MESSAGE as u64 + 1)
                .read_to_end(&mut message)
            {
                Ok(_) if message.is_empty() => {}
                Ok(_) if message.len() > MAX_MESSAGE => {
                    tracing::warn!("dropping oversized IPC message");
                }
                Ok(_) => handler(message),
                Err(e) => tracing::debug!(error = %e, "IPC read failed"),
            }
        });
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows_sys::Win32::Foundation::{
        ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };

    use super::{Handler, MAX_MESSAGE, handle};

    /// Owns a pipe instance until it is wrapped in a `File`.
    pub struct Instance(HANDLE);

    // SAFETY: a pipe handle may be used from any thread.
    unsafe impl Send for Instance {}

    impl Drop for Instance {
        fn drop(&mut self) {
            // SAFETY: we own the handle and nothing else closes it.
            drop(unsafe { File::from_raw_handle(self.0) });
        }
    }

    fn create(name: &str, first: bool) -> io::Result<Instance> {
        let wide: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let flags = PIPE_ACCESS_INBOUND
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // The default security descriptor lets only the creator (and admins/SYSTEM) write.
        // SAFETY: `wide` is NUL-terminated and outlives the call; null security attributes are allowed.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                flags,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                0,
                MAX_MESSAGE as u32,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Instance(handle))
    }

    pub fn bind(name: &str) -> io::Result<Instance> {
        create(name, true)
    }

    pub fn accept_loop(first: Instance, name: &str, stopping: &AtomicBool, handler: Handler) {
        let mut next = Some(first);
        while !stopping.load(Ordering::SeqCst) {
            let instance = match next.take().map_or_else(|| create(name, false), Ok) {
                Ok(instance) => instance,
                Err(e) => {
                    tracing::warn!(error = %e, "creating IPC pipe instance failed; listener stopped");
                    return;
                }
            };
            // SAFETY: a valid, unconnected pipe handle; blocking mode, no OVERLAPPED.
            let connected = unsafe { ConnectNamedPipe(instance.0, std::ptr::null_mut()) } != 0
                // SAFETY: reads this thread's last error.
                || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            if !connected || stopping.load(Ordering::SeqCst) {
                continue;
            }
            let handle_value = instance.0;
            std::mem::forget(instance);
            // SAFETY: ownership moves from `instance` (forgotten above) to the File.
            handle(
                unsafe { File::from_raw_handle(handle_value) },
                handler.clone(),
            );
        }
    }

    pub fn connect(name: &str) -> io::Result<File> {
        std::fs::OpenOptions::new().write(true).open(name)
    }

    pub fn is_busy(e: &io::Error) -> bool {
        e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
    }

    pub fn cleanup(_name: &str) {}
}

#[cfg(unix)]
mod imp {
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{Handler, handle};

    pub fn bind(name: &str) -> io::Result<UnixListener> {
        UnixListener::bind(name)
    }

    pub fn accept_loop(
        listener: UnixListener,
        _name: &str,
        stopping: &AtomicBool,
        handler: Handler,
    ) {
        for stream in listener.incoming() {
            if stopping.load(Ordering::SeqCst) {
                return;
            }
            if let Ok(stream) = stream {
                handle(stream, handler.clone());
            }
        }
    }

    pub fn connect(name: &str) -> io::Result<UnixStream> {
        UnixStream::connect(name)
    }

    pub fn is_busy(e: &io::Error) -> bool {
        e.kind() == io::ErrorKind::WouldBlock
    }

    pub fn cleanup(name: &str) {
        let _ = std::fs::remove_file(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn delivers_messages_from_concurrent_clients() {
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let listener = Listener::start(Arc::new(move |m| {
            tx.lock().unwrap().send(m).unwrap();
        }))
        .unwrap();
        let endpoint = listener.endpoint().to_string();
        let senders: Vec<_> = (0..8)
            .map(|i| {
                let endpoint = endpoint.clone();
                thread::spawn(move || send(&endpoint, format!("message {i}").as_bytes()).unwrap())
            })
            .collect();
        for s in senders {
            s.join().unwrap();
        }
        let mut got: Vec<String> = (0..8)
            .map(|_| String::from_utf8(rx.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap())
            .collect();
        got.sort();
        let mut want: Vec<String> = (0..8).map(|i| format!("message {i}")).collect();
        want.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn oversized_messages_are_dropped_and_endpoints_are_unique() {
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let a = Listener::start(Arc::new(move |m| {
            tx.lock().unwrap().send(m).unwrap();
        }))
        .unwrap();
        let b = Listener::start(Arc::new(|_| {})).unwrap();
        assert_ne!(a.endpoint(), b.endpoint());
        send(a.endpoint(), &vec![b'x'; MAX_MESSAGE + 1]).unwrap();
        send(a.endpoint(), b"small").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), b"small");
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn sending_to_a_missing_endpoint_fails() {
        let listener = Listener::start(Arc::new(|_| {})).unwrap();
        let endpoint = listener.endpoint().to_string();
        drop(listener);
        assert!(send(&format!("{endpoint}-missing"), b"x").is_err());
    }
}
