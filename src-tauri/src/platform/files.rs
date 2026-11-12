//! Showing a folder in the OS file browser (Explorer, Finder, or the desktop's default).

use std::io;
use std::path::Path;
use std::process::Command;

/// Opens `dir` in the native file browser. Returns once the browser is launched, not closed.
pub fn open_in_file_browser(dir: &Path) -> io::Result<()> {
    #[cfg(windows)]
    let program = "explorer.exe";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    let mut child = Command::new(program).arg(dir).spawn()?;
    // Explorer exits with 1 even on success, so the status means nothing; wait only to reap it.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
