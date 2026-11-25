//! Local request/response IPC: length-prefixed frames in both directions over a Unix socket in a
//! private directory, or a named pipe restricted to the current user on Windows.
//!
//! Separate from the one-way attention channel (`ipc.rs`). Used by the Organizer MCP bridge. A
//! client connects, then exchanges frames; the handler sees the connection as a [`Conn`] and does
//! its own framing on it. Each read has a total deadline, frames are capped, and only
//! [`MAX_CONNECTIONS`] are served at once, so slow or hostile clients can't block the others.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Connections served at once; more are closed immediately. Organizer waits hold one each.
pub const MAX_CONNECTIONS: usize = 64;
/// How long a client keeps retrying a busy or not-yet-created endpoint.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// One client connection, handed to the handler on its own thread.
pub struct Conn {
    stream: imp::Stream,
}

pub type Handler = Arc<dyn Fn(&mut Conn) + Send + Sync>;

impl Conn {
    /// Reads one frame, which must arrive in full within `deadline` and be at most `max` bytes.
    pub fn read_frame(&mut self, max: usize, deadline: Duration) -> io::Result<Vec<u8>> {
        let until = Instant::now() + deadline;
        let mut len = [0u8; 4];
        self.stream.read_exact_until(&mut len, until)?;
        let len = u32::from_le_bytes(len) as usize;
        if len > max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "frame too large",
            ));
        }
        let mut frame = vec![0u8; len];
        self.stream.read_exact_until(&mut frame, until)?;
        Ok(frame)
    }

    pub fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        write_frame(&mut self.stream, frame)
    }
}

fn write_frame(stream: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    let len = u32::try_from(frame.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    let mut message = Vec::with_capacity(4 + frame.len());
    message.extend_from_slice(&len.to_le_bytes());
    message.extend_from_slice(frame);
    stream.write_all(&message)?;
    stream.flush()
}

fn read_frame_blocking(stream: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut frame = vec![0u8; len];
    stream.read_exact(&mut frame)?;
    Ok(frame)
}

/// Accepts connections until dropped.
pub struct Server {
    endpoint: String,
    stopping: Arc<AtomicBool>,
    _cleanup: imp::Cleanup,
}

impl Server {
    /// Listens on a fresh, private endpoint unique to this process and call.
    pub fn start(handler: Handler) -> io::Result<Self> {
        let (endpoint, first, cleanup) = imp::bind()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let (name, stop) = (endpoint.clone(), stopping.clone());
        thread::Builder::new()
            .name("rpc-listener".into())
            .spawn(move || {
                let active = Arc::new(AtomicUsize::new(0));
                imp::accept_loop(first, &name, &stop, &mut |stream| {
                    serve(stream, &handler, &active);
                });
            })?;
        Ok(Self {
            endpoint,
            stopping,
            _cleanup: cleanup,
        })
    }

    /// What clients pass to [`Client::connect`].
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Wake the blocked accept so the thread sees the flag.
        let _ = imp::connect(&self.endpoint);
    }
}

/// Releases a connection slot when the connection's thread ends.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn serve(stream: imp::Stream, handler: &Handler, active: &Arc<AtomicUsize>) {
    if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
        active.fetch_sub(1, Ordering::SeqCst);
        tracing::warn!("too many organizer connections; refusing one");
        return;
    }
    let slot = Slot(active.clone());
    let handler = handler.clone();
    let spawned = thread::Builder::new()
        .name("rpc-client".into())
        .spawn(move || {
            let _slot = slot;
            handler(&mut Conn { stream });
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "couldn't start an organizer connection thread");
    }
}

/// The client end of one connection.
pub struct Client {
    stream: imp::ClientStream,
}

impl Client {
    /// Connects, retrying briefly while the endpoint is busy.
    pub fn connect(endpoint: &str) -> io::Result<Self> {
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        loop {
            match imp::connect(endpoint) {
                Ok(stream) => return Ok(Self { stream }),
                Err(e) if imp::is_busy(&e) && Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        write_frame(&mut self.stream, frame)
    }

    /// Waits for the server's reply, however long the operation takes.
    pub fn read_frame(&mut self, max: usize) -> io::Result<Vec<u8>> {
        read_frame_blocking(&mut self.stream, max)
    }
}

#[cfg(unix)]
mod imp {
    use std::io::{self, Read};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    pub type Stream = UnixStream;
    pub type ClientStream = UnixStream;

    /// Removes the socket and its private directory.
    pub struct Cleanup(PathBuf);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join(SOCKET));
            let _ = std::fs::remove_dir(&self.0);
        }
    }

    const SOCKET: &str = "s";

    /// A fresh `0700` directory (creation fails if anything already has the name) holding a
    /// `0600` socket. The runtime directory is preferred: it is already private to the user.
    pub fn bind() -> io::Result<(String, UnixListener, Cleanup)> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let unique = uuid::Uuid::new_v4().simple().to_string();
        // Socket paths are limited to ~100 bytes; keep it short.
        let dir = base.join(format!("ao-{}", &unique[..16]));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let cleanup = Cleanup(dir.clone());
        let path = dir.join(SOCKET);
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        Ok((path.to_string_lossy().into_owned(), listener, cleanup))
    }

    pub fn accept_loop(
        listener: UnixListener,
        _name: &str,
        stopping: &AtomicBool,
        serve: &mut dyn FnMut(Stream),
    ) {
        for stream in listener.incoming() {
            if stopping.load(Ordering::SeqCst) {
                return;
            }
            if let Ok(stream) = stream {
                serve(stream);
            }
        }
    }

    pub fn connect(name: &str) -> io::Result<UnixStream> {
        UnixStream::connect(name)
    }

    pub fn is_busy(e: &io::Error) -> bool {
        e.kind() == io::ErrorKind::WouldBlock
    }

    pub trait ReadUntil {
        fn read_exact_until(&mut self, buf: &mut [u8], until: Instant) -> io::Result<()>;
    }

    impl ReadUntil for UnixStream {
        /// The timeout is re-armed with the time left before each read, so trickling bytes can't
        /// extend the deadline.
        fn read_exact_until(&mut self, mut buf: &mut [u8], until: Instant) -> io::Result<()> {
            while !buf.is_empty() {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                self.set_read_timeout(Some(left))?;
                match self.read(buf) {
                    Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                    Ok(n) => buf = &mut buf[n..],
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::io::{self, Read};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Instant;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::IO::CancelIoEx;
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub type Stream = File;
    pub type ClientStream = File;

    pub struct Cleanup;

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

    /// A security descriptor granting the current user, and nobody else, full access.
    struct Descriptor(PSECURITY_DESCRIPTOR);

    // SAFETY: the descriptor is immutable after creation and freed once.
    unsafe impl Send for Descriptor {}

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe { LocalFree(self.0 as _) };
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn current_user_sid() -> io::Result<String> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the pseudo handle needs no closing; `token` receives a new handle.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut len = 0u32;
            // SAFETY: a size query with no buffer.
            unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len) };
            // u64 elements keep the buffer aligned for TOKEN_USER.
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            // SAFETY: `buf` holds at least `len` bytes.
            if unsafe {
                GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len)
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the call filled `buf` with a TOKEN_USER whose SID points into `buf`.
            let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
            let mut text: *mut u16 = std::ptr::null_mut();
            // SAFETY: `sid` is valid while `buf` lives; `text` receives a LocalAlloc'd string.
            if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a NUL-terminated wide string from the call above.
            let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
            let value = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
            // SAFETY: allocated by ConvertSidToStringSidW.
            unsafe { LocalFree(text as _) };
            Ok(value)
        })();
        // SAFETY: opened above.
        unsafe { CloseHandle(token) };
        result
    }

    fn descriptor() -> io::Result<Descriptor> {
        // Protected DACL: generic all for the user, nothing inherited, nothing for anyone else.
        let sddl = wide(&format!("D:P(A;;GA;;;{})", current_user_sid()?));
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; `sd` receives a LocalAlloc'd descriptor.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Descriptor(sd))
    }

    fn create(name: &str, first: bool, sd: &Descriptor) -> io::Result<Instance> {
        let name = wide(name);
        let flags = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // SAFETY: `name` is NUL-terminated; `attributes` and its descriptor outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                flags,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Instance(handle))
    }

    /// The listener's first pipe instance plus the descriptor for later ones.
    pub struct First(Instance, Descriptor);

    pub fn bind() -> io::Result<(String, First, Cleanup)> {
        let unique = format!("{}-{}", std::process::id(), uuid::Uuid::new_v4().simple());
        let name = format!(r"\\.\pipe\agent-organizer-rpc-{unique}");
        let sd = descriptor()?;
        let first = create(&name, true, &sd)?;
        Ok((name, First(first, sd), Cleanup))
    }

    pub fn accept_loop(
        first: First,
        name: &str,
        stopping: &AtomicBool,
        serve: &mut dyn FnMut(Stream),
    ) {
        let First(first, sd) = first;
        let mut next = Some(first);
        while !stopping.load(Ordering::SeqCst) {
            let instance = match next.take().map_or_else(|| create(name, false, &sd), Ok) {
                Ok(instance) => instance,
                Err(e) => {
                    tracing::warn!(error = %e, "creating an organizer pipe instance failed; listener stopped");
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
            let handle = instance.0;
            std::mem::forget(instance);
            // SAFETY: ownership moves from `instance` (forgotten above) to the File.
            serve(unsafe { File::from_raw_handle(handle) });
        }
    }

    pub fn connect(name: &str) -> io::Result<File> {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
    }

    pub fn is_busy(e: &io::Error) -> bool {
        e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
    }

    pub trait ReadUntil {
        fn read_exact_until(&mut self, buf: &mut [u8], until: Instant) -> io::Result<()>;
    }

    /// Cancels the handle's pending I/O at the deadline unless dropped first. Synchronous pipe
    /// reads have no timeout of their own.
    struct Watchdog(Arc<(Mutex<bool>, Condvar)>);

    impl Watchdog {
        fn arm(handle: HANDLE, until: Instant) -> Self {
            let done = Arc::new((Mutex::new(false), Condvar::new()));
            let shared = done.clone();
            let handle = handle as usize;
            std::thread::spawn(move || {
                let (lock, changed) = &*shared;
                let mut finished = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !*finished {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        // SAFETY: the handle stays open until the watchdog is dropped, which waits
                        // for nothing but sets `finished` under this lock first.
                        unsafe { CancelIoEx(handle as HANDLE, std::ptr::null()) };
                        return;
                    }
                    finished = changed
                        .wait_timeout(finished, left)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            });
            Self(done)
        }
    }

    impl Drop for Watchdog {
        fn drop(&mut self) {
            let (lock, changed) = &*self.0;
            *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
            changed.notify_all();
        }
    }

    impl ReadUntil for File {
        fn read_exact_until(&mut self, buf: &mut [u8], until: Instant) -> io::Result<()> {
            if Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let _watchdog = Watchdog::arm(self.as_raw_handle() as HANDLE, until);
            self.read_exact(buf).map_err(|e| {
                if Instant::now() >= until {
                    io::ErrorKind::TimedOut.into()
                } else {
                    e
                }
            })
        }
    }
}

use imp::ReadUntil;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    const MAX: usize = 1024;

    fn echo_server() -> Server {
        Server::start(Arc::new(|conn: &mut Conn| {
            while let Ok(frame) = conn.read_frame(MAX, Duration::from_millis(300)) {
                if conn.write_frame(&frame).is_err() {
                    return;
                }
            }
        }))
        .unwrap()
    }

    #[test]
    fn frames_round_trip_and_endpoints_are_unique() {
        let a = echo_server();
        let b = echo_server();
        assert_ne!(a.endpoint(), b.endpoint());
        let mut client = Client::connect(a.endpoint()).unwrap();
        for message in [&b"hello"[..], b"", &[7u8; MAX]] {
            client.write_frame(message).unwrap();
            assert_eq!(client.read_frame(MAX).unwrap(), message);
        }
    }

    #[test]
    fn oversized_frames_close_the_connection() {
        let server = echo_server();
        let mut client = Client::connect(server.endpoint()).unwrap();
        client.write_frame(&vec![1u8; MAX + 1]).unwrap();
        assert!(client.read_frame(MAX).is_err());
    }

    #[test]
    fn slow_clients_time_out_without_blocking_others() {
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let server = Server::start(Arc::new(move |conn: &mut Conn| {
            let started = Instant::now();
            let result = conn.read_frame(MAX, Duration::from_millis(300));
            tx.lock()
                .unwrap()
                .send((result.map_err(|e| e.kind()), started.elapsed()))
                .unwrap();
        }))
        .unwrap();
        // Sends half a length prefix, then a byte at a time: never a whole frame.
        let mut slow = Client::connect(server.endpoint()).unwrap();
        imp_write(&mut slow, &[5, 0]);
        let trickle = thread::spawn(move || {
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(100));
                if imp_write_result(&mut slow, &[0]).is_err() {
                    return;
                }
            }
        });
        let mut quick = Client::connect(server.endpoint()).unwrap();
        quick.write_frame(b"ok").unwrap();
        let mut results: Vec<_> = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        results.sort_by_key(|(_, elapsed)| *elapsed);
        assert_eq!(results[0].0, Ok(b"ok".to_vec()));
        assert!(results[1].0.is_err(), "{:?}", results[1]);
        assert!(results[1].1 < Duration::from_secs(2), "{:?}", results[1]);
        let _ = trickle.join();
    }

    #[test]
    fn connections_beyond_the_cap_are_refused() {
        let release = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let held = release.clone();
        let server = Server::start(Arc::new(move |conn: &mut Conn| {
            let (lock, changed) = &*held;
            let mut done = lock.lock().unwrap();
            while !*done {
                done = changed.wait(done).unwrap();
            }
            let _ = conn.write_frame(b"served");
        }))
        .unwrap();
        let clients: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| Client::connect(server.endpoint()).unwrap())
            .collect();
        thread::sleep(Duration::from_millis(200));
        let mut extra = Client::connect(server.endpoint()).unwrap();
        assert!(extra.read_frame(MAX).is_err());
        *release.0.lock().unwrap() = true;
        release.1.notify_all();
        for mut client in clients {
            assert_eq!(client.read_frame(MAX).unwrap(), b"served");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_and_its_directory_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let server = echo_server();
        let socket = std::path::Path::new(server.endpoint());
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(socket), 0o600);
        assert_eq!(mode(socket.parent().unwrap()), 0o700);
        let dir = socket.parent().unwrap().to_path_buf();
        drop(server);
        assert!(!dir.exists());
    }

    fn imp_write(client: &mut Client, bytes: &[u8]) {
        imp_write_result(client, bytes).unwrap();
    }

    fn imp_write_result(client: &mut Client, bytes: &[u8]) -> io::Result<()> {
        client.stream.write_all(bytes)?;
        client.stream.flush()
    }
}
