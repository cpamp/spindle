//! Console behaviour that child processes inherit from this process.

/// Makes sure sessions receive Ctrl+C.
///
/// Windows keeps an "ignore Ctrl+C" flag per process that children inherit. It is set for
/// anything started with `CREATE_NEW_PROCESS_GROUP` (or by an ancestor calling
/// `SetConsoleCtrlHandler(NULL, TRUE)`), e.g. when launched through WSL interop. If we inherited
/// it, every shell and agent we spawn would silently ignore Ctrl+C, so clear it once before the
/// first spawn. This process has no console in release builds, so nothing else changes.
pub fn ensure_children_receive_ctrl_c() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            // SAFETY: a NULL handler with FALSE only clears this process's ignore flag.
            let ok = unsafe { windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 0) };
            if ok == 0 {
                tracing::warn!(error = %std::io::Error::last_os_error(), "couldn't re-enable Ctrl+C for sessions");
            }
        });
    }
}
