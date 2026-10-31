//! Ownership of a session's whole process tree.
//!
//! Windows: a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Descendants join the job
//! automatically, and if this process dies the OS closes the handle and kills the tree.
//! Unix (unverified for now): the PTY child is a session leader, so its process group is
//! signalled.

use std::io;

pub struct ProcessTree {
    #[cfg(windows)]
    job: windows::Job,
    #[cfg(unix)]
    pgid: std::sync::atomic::AtomicI32,
}

impl ProcessTree {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            #[cfg(windows)]
            job: windows::Job::new()?,
            #[cfg(unix)]
            pgid: std::sync::atomic::AtomicI32::new(0),
        })
    }

    /// Puts a freshly spawned child (and therefore its future descendants) into this tree.
    pub fn adopt(&self, child: &dyn portable_pty::Child) -> io::Result<()> {
        #[cfg(windows)]
        {
            let handle = child
                .as_raw_handle()
                .ok_or_else(|| io::Error::other("child has no process handle"))?;
            self.job.assign(handle)
        }
        #[cfg(unix)]
        {
            let pid = child
                .process_id()
                .ok_or_else(|| io::Error::other("child has no pid"))?;
            self.pgid
                .store(pid as i32, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    /// Kills every process in the tree. Safe to call repeatedly.
    pub fn terminate(&self) -> io::Result<()> {
        #[cfg(windows)]
        {
            self.job.terminate()
        }
        #[cfg(unix)]
        {
            let pgid = self.pgid.load(std::sync::atomic::Ordering::SeqCst);
            if pgid > 0 {
                // SAFETY: plain syscall; ESRCH (already gone) is fine.
                unsafe { libc::killpg(pgid, libc::SIGKILL) };
            }
            Ok(())
        }
    }
}

#[cfg(unix)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::RawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// Exit code given to processes killed by `terminate`.
    const TERMINATED_EXIT_CODE: u32 = 1;

    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel handle usable from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> io::Result<Self> {
            // SAFETY: null attributes and name create an anonymous job.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(handle);
            // SAFETY: zeroed is a valid initial value for this plain C struct.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` is the struct matching the information class, with its exact size.
            let ok = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        pub fn assign(&self, process: RawHandle) -> io::Result<()> {
            // SAFETY: both handles are valid for the duration of the call.
            if unsafe { AssignProcessToJobObject(self.0, process as HANDLE) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn terminate(&self) -> io::Result<()> {
            // SAFETY: valid job handle.
            if unsafe { TerminateJobObject(self.0, TERMINATED_EXIT_CODE) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // Closing the last handle kills anything still in the job (KILL_ON_JOB_CLOSE).
            // SAFETY: we own the handle.
            unsafe { CloseHandle(self.0) };
        }
    }
}
