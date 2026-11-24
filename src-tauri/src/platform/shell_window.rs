//! Opening an interactive shell in its own OS window (outside the app), started in a folder.

use std::io;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellWindow {
    /// The OS's usual terminal: Windows Terminal (else cmd), Terminal.app, or the desktop's.
    Terminal,
    /// PowerShell 7 when installed, else Windows PowerShell. Windows only.
    PowerShell,
}

/// Opens `kind` in `dir`. Returns once the window is launched, not closed.
pub fn open_shell_window(dir: &Path, kind: ShellWindow) -> io::Result<()> {
    let mut child = command(dir, kind)?.spawn()?;
    // Terminal launchers often exit right away; wait only to reap the child.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn command(dir: &Path, kind: ShellWindow) -> io::Result<Command> {
    use std::os::windows::process::CommandExt;
    // Release builds have no console, so console shells need one of their own.
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut cmd = match kind {
        ShellWindow::Terminal => match which::which("wt.exe") {
            Ok(wt) => {
                let mut cmd = Command::new(wt);
                cmd.arg("-d").arg(dir);
                cmd
            }
            Err(_) => {
                let mut cmd = Command::new("cmd.exe");
                cmd.creation_flags(CREATE_NEW_CONSOLE);
                cmd
            }
        },
        ShellWindow::PowerShell => {
            let exe = which::which("pwsh.exe").unwrap_or_else(|_| "powershell.exe".into());
            let mut cmd = Command::new(exe);
            cmd.arg("-NoExit").creation_flags(CREATE_NEW_CONSOLE);
            cmd
        }
    };
    cmd.current_dir(dir);
    Ok(cmd)
}

#[cfg(target_os = "macos")]
fn command(dir: &Path, kind: ShellWindow) -> io::Result<Command> {
    if kind == ShellWindow::PowerShell {
        return Err(unsupported());
    }
    let mut cmd = Command::new("open");
    cmd.args(["-a", "Terminal"]).arg(dir);
    Ok(cmd)
}

/// `$TERMINAL`, then the Debian alternative, then common desktop terminals. Each opens in the
/// current directory, so no per-terminal folder flag is needed.
#[cfg(all(unix, not(target_os = "macos")))]
fn command(dir: &Path, kind: ShellWindow) -> io::Result<Command> {
    if kind == ShellWindow::PowerShell {
        return Err(unsupported());
    }
    const CANDIDATES: &[&str] = &[
        "x-terminal-emulator",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "kitty",
        "alacritty",
        "wezterm",
        "foot",
        "xterm",
    ];
    let preferred = std::env::var("TERMINAL")
        .ok()
        .filter(|t| !t.trim().is_empty());
    let program = preferred
        .iter()
        .map(String::as_str)
        .chain(CANDIDATES.iter().copied())
        .find_map(|name| which::which(name).ok())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no terminal emulator found; set $TERMINAL",
            )
        })?;
    let mut cmd = Command::new(program);
    cmd.current_dir(dir);
    Ok(cmd)
}

#[cfg(not(windows))]
fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "PowerShell is only offered on Windows",
    )
}
