//! `agent-organizer claude-status-line`: Claude Code's status-line command inside a session.
//! Reports context and plan usage to the app over local IPC (like the attention hook, D35), then
//! runs the user's own status line with the same input and prints its output, so their footer
//! still shows. It never fails Claude Code: errors print nothing.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::events;
use super::hook::{ENDPOINT_VAR, SESSION_VAR, message};
use crate::domain::ProviderId;
use crate::platform::ipc;

pub const SUBCOMMAND: &str = "claude-status-line";
/// The status-line input is a small JSON object; cap what we read anyway.
const STDIN_MAX: u64 = 1024 * 1024;

pub fn run() {
    let mut input = Vec::new();
    if std::io::stdin()
        .take(STDIN_MAX)
        .read_to_end(&mut input)
        .is_err()
    {
        return;
    }
    report(&input);
    if let Some(command) = user_status_line(None).as_ref().and_then(user_command) {
        // Errors are dropped on purpose: a failing status line must not disturb Claude Code.
        let _ = run_user_command(&command, &input);
    }
}

fn report(input: &[u8]) -> Option<()> {
    let event = events::parse_claude_status(input)?;
    let endpoint = std::env::var(ENDPOINT_VAR).ok()?;
    let session = std::env::var(SESSION_VAR).ok()?.parse().ok()?;
    ipc::send(&endpoint, &message(session, ProviderId::ClaudeCode, event)).ok()
}

/// The `statusLine` object from the user's Claude Code settings, if it's a command.
/// `config_dir` overrides where they live (otherwise `CLAUDE_CONFIG_DIR`, then `~/.claude`).
pub fn user_status_line(config_dir: Option<&Path>) -> Option<serde_json::Value> {
    let dir = match config_dir {
        Some(dir) => dir.to_path_buf(),
        None => claude_config_dir()?,
    };
    let text = std::fs::read_to_string(dir.join("settings.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    let status_line = settings.get("statusLine")?;
    (status_line.get("type")?.as_str()? == "command").then(|| status_line.clone())
}

fn claude_config_dir() -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR") {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => Some(std::env::home_dir()?.join(".claude")),
    }
}

/// The user's command, unless it is empty or would run this helper again.
fn user_command(status_line: &serde_json::Value) -> Option<String> {
    let command = status_line.get("command")?.as_str()?.trim();
    (!command.is_empty() && !command.contains(SUBCOMMAND)).then(|| command.to_owned())
}

/// Runs `command` through the shell Claude Code would use, feeding it `input`, and copies its
/// stdout to ours.
fn run_user_command(command: &str, input: &[u8]) -> std::io::Result<()> {
    let mut child = shell(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    // A command that ignores stdin may close it early; that's fine.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    let output = child.wait_with_output()?;
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(&output.stdout)?;
    stdout.flush()
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(command);
    cmd
}

/// Claude Code on Windows runs commands in Git Bash when it can find it, else PowerShell.
#[cfg(windows)]
fn shell(command: &str) -> Command {
    match git_bash() {
        Some(bash) => {
            let mut cmd = Command::new(bash);
            cmd.arg("-c").arg(command);
            cmd
        }
        None => {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-NonInteractive", "-Command"])
                .arg(command);
            cmd
        }
    }
}

/// `CLAUDE_CODE_GIT_BASH_PATH`, else `bin\bash.exe` beside Git's `cmd\git.exe`. A bare `bash` on
/// PATH may be WSL's launcher, which would run the command in Linux.
#[cfg(windows)]
fn git_bash() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from)
        && path.is_file()
    {
        return Some(path);
    }
    let git = which::which("git").ok()?;
    let bash = git.parent()?.parent()?.join("bin").join("bash.exe");
    bash.is_file().then_some(bash)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config_dir(settings: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ao-status-line-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), settings).unwrap();
        dir
    }

    #[test]
    fn reads_the_users_command_status_line() {
        let dir = config_dir(
            r#"{"statusLine":{"type":"command","command":"~/bin/footer.sh","padding":1}}"#,
        );
        let status_line = user_status_line(Some(&dir)).unwrap();
        assert_eq!(status_line["padding"], 1);
        assert_eq!(
            user_command(&status_line).as_deref(),
            Some("~/bin/footer.sh")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ignores_missing_or_unusable_settings() {
        for settings in ["{}", "not json", r#"{"statusLine":{"type":"static"}}"#] {
            let dir = config_dir(settings);
            assert_eq!(user_status_line(Some(&dir)), None, "{settings}");
            std::fs::remove_dir_all(dir).unwrap();
        }
        let missing = std::env::temp_dir().join("ao-status-line-missing");
        assert_eq!(user_status_line(Some(&missing)), None);
    }

    #[test]
    fn never_runs_itself_or_an_empty_command() {
        for command in ["", "  ", "agent-organizer claude-status-line"] {
            let status_line = serde_json::json!({ "type": "command", "command": command });
            assert_eq!(user_command(&status_line), None, "{command:?}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn user_command_gets_the_input() {
        // Exercise the same path run() uses, capturing via a file since stdout is ours.
        let out = std::env::temp_dir().join(format!("ao-status-line-{}", uuid::Uuid::new_v4()));
        let command = format!("cat > '{}'", out.display());
        run_user_command(&command, b"{\"model\":{}}").unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"{\"model\":{}}");
        std::fs::remove_file(out).unwrap();
    }
}
