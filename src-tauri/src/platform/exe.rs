//! Executable resolution and launch-command construction.
//!
//! Windows needs care: npm-installed CLIs are `.cmd` shims, which `CreateProcessW` can only run
//! through `cmd.exe`, and cmd.exe parses its command line with rules that MSVC-style quoting
//! (what portable-pty applies) does not protect against. See `docs/decisions.md` D7.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Environment variable carrying the cmd-quoted command line for batch-file launches.
pub const BATCH_LAUNCH_VAR: &str = "AO_LAUNCH";

#[derive(Debug, thiserror::Error)]
pub enum ExeError {
    #[error("No executable was given.")]
    Empty,
    #[error(
        "'{name}' was not found on PATH. Check that it is installed, or enter its full path \
         (apps started from Explorer may see a different PATH than your terminal)."
    )]
    NotFound { name: String },
    #[error("'{}' does not exist or is not an executable file.", .0.display())]
    NotExecutable(PathBuf),
    #[error(
        "Argument {index} can't be passed to the batch file '{}': it contains {what}. \
         Point the executable at the underlying program instead.",
        program.display()
    )]
    UnsafeBatchArgument {
        program: PathBuf,
        index: usize,
        what: &'static str,
    },
}

/// Resolves `program` to an absolute path to an executable file.
///
/// A bare name is searched for on `path_env` (with `PATHEXT` on Windows); a name containing a
/// path separator is resolved against `cwd`.
pub fn resolve(program: &str, cwd: &Path, path_env: Option<&OsStr>) -> Result<PathBuf, ExeError> {
    let program = program.trim();
    if program.is_empty() {
        return Err(ExeError::Empty);
    }
    let has_separator = program.contains('/') || (cfg!(windows) && program.contains('\\'));
    match which::which_in(program, path_env, cwd) {
        Ok(path) if is_launchable(&path) => Ok(path),
        _ if has_separator || Path::new(program).is_absolute() => {
            Err(ExeError::NotExecutable(cwd.join(program)))
        }
        _ => Err(ExeError::NotFound {
            name: program.to_string(),
        }),
    }
}

/// On Windows, only files `CreateProcessW` can start (directly or via cmd.exe) count. This
/// rejects e.g. the extensionless sh scripts npm installs next to its `.cmd` shims.
fn is_launchable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    if cfg!(windows) {
        let ext = path
            .extension()
            .and_then(OsStr::to_str)
            .map(str::to_ascii_lowercase);
        matches!(ext.as_deref(), Some("exe" | "com" | "cmd" | "bat"))
    } else {
        true
    }
}

/// What to actually hand to the PTY for a resolved executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

pub fn is_batch_file(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// Builds the launch command for `program` (already resolved) and `args`.
///
/// Batch files are run as `cmd.exe /d /v:off /c %AO_LAUNCH%`. The variable reference contains
/// no spaces or quotes, so it survives portable-pty's quoting untouched; cmd.exe expands it
/// once and then parses the line we quoted for cmd's rules.
pub fn launch_command(
    program: &Path,
    args: &[String],
    comspec: &Path,
) -> Result<LaunchCommand, ExeError> {
    if !is_batch_file(program) {
        return Ok(LaunchCommand {
            program: program.to_path_buf(),
            args: args.to_vec(),
            env: Vec::new(),
        });
    }
    let line = batch_command_line(program, args)?;
    Ok(LaunchCommand {
        program: comspec.to_path_buf(),
        args: ["/d", "/v:off", "/c"]
            .into_iter()
            .map(String::from)
            .chain([format!("%{BATCH_LAUNCH_VAR}%")])
            .collect(),
        env: vec![(BATCH_LAUNCH_VAR.to_string(), line)],
    })
}

/// The command interpreter used for batch files.
pub fn comspec() -> PathBuf {
    if let Some(path) = std::env::var_os("ComSpec") {
        return PathBuf::from(path);
    }
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("System32").join("cmd.exe")
}

/// Quotes a command line for cmd.exe running a batch file.
///
/// Inside double quotes cmd treats `& | < > ^ ( )` literally, and `%` is not re-expanded after
/// the single expansion of `%AO_LAUNCH%`. A `"` inside an argument can't be represented
/// reliably, and CR/LF end the command, so those are rejected.
fn batch_command_line(program: &Path, args: &[String]) -> Result<String, ExeError> {
    let unsafe_arg = |index: usize, what: &'static str| ExeError::UnsafeBatchArgument {
        program: program.to_path_buf(),
        index,
        what,
    };
    let mut line = format!("\"{}\"", program.display());
    for (i, arg) in args.iter().enumerate() {
        let index = i + 1;
        if arg.contains('"') {
            return Err(unsafe_arg(index, "a double quote"));
        }
        if arg.contains(['\r', '\n']) {
            return Err(unsafe_arg(index, "a line break"));
        }
        if arg.contains('\0') {
            return Err(unsafe_arg(index, "a NUL character"));
        }
        line.push(' ');
        if needs_batch_quotes(arg) {
            line.push('"');
            line.push_str(arg);
            // The target program parses argv MSVC-style, where `\"` is an escaped quote, so
            // trailing backslashes must be doubled to keep the closing quote.
            let trailing = arg.len() - arg.trim_end_matches('\\').len();
            line.extend(std::iter::repeat_n('\\', trailing));
            line.push('"');
        } else {
            line.push_str(arg);
        }
    }
    Ok(line)
}

fn needs_batch_quotes(arg: &str) -> bool {
    arg.is_empty()
        || arg.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%' | '!' | ',' | ';' | '='
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ao-exe-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_executable(path: &Path) {
        fs::write(path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn empty_program_is_rejected() {
        let dir = temp_dir("empty");
        assert!(matches!(resolve("  ", &dir, None), Err(ExeError::Empty)));
    }

    #[test]
    fn missing_bare_name_reports_not_found() {
        let dir = temp_dir("missing");
        let path = std::env::join_paths([&dir]).unwrap();
        let err = resolve("definitely-not-a-real-tool", &dir, Some(&path)).unwrap_err();
        assert!(matches!(err, ExeError::NotFound { .. }));
        assert!(err.to_string().contains("definitely-not-a-real-tool"));
    }

    #[test]
    fn missing_path_reports_not_executable() {
        let dir = temp_dir("missing-path");
        let err = resolve("./nope/tool", &dir, None).unwrap_err();
        assert!(matches!(err, ExeError::NotExecutable(_)));
    }

    #[test]
    fn finds_tool_on_path_in_directory_with_spaces() {
        let dir = temp_dir("with spaces");
        let name = if cfg!(windows) { "tool.exe" } else { "tool" };
        make_executable(&dir.join(name));
        let path = std::env::join_paths([&dir]).unwrap();
        let found = resolve("tool", Path::new("."), Some(&path)).unwrap();
        assert_eq!(found, dir.join(name));
    }

    #[cfg(windows)]
    #[test]
    fn prefers_cmd_shim_over_extensionless_script() {
        let dir = temp_dir("shim");
        fs::write(dir.join("codex"), "#!/bin/sh").unwrap();
        fs::write(dir.join("codex.cmd"), "@echo off").unwrap();
        let path = std::env::join_paths([&dir]).unwrap();
        let found = resolve("codex", Path::new("."), Some(&path)).unwrap();
        assert!(
            found
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cmd"))
        );
    }

    #[test]
    fn non_batch_programs_launch_directly() {
        let cmd = launch_command(
            Path::new("C:/tools/app.exe"),
            &args(&["a b", "\"q\""]),
            Path::new("cmd.exe"),
        )
        .unwrap();
        assert_eq!(cmd.program, Path::new("C:/tools/app.exe"));
        assert_eq!(cmd.args, args(&["a b", "\"q\""]));
        assert!(cmd.env.is_empty());
    }

    #[test]
    fn batch_files_go_through_cmd_with_env_indirection() {
        let cmd = launch_command(
            Path::new("C:/Program Files/nodejs/codex.CMD"),
            &args(&[
                "--model",
                "a b",
                "x&y",
                "",
                "plain",
                "C:\\dir\\",
                "C:\\my dir\\",
            ]),
            Path::new("C:/Windows/System32/cmd.exe"),
        )
        .unwrap();
        assert_eq!(cmd.program, Path::new("C:/Windows/System32/cmd.exe"));
        assert_eq!(cmd.args, args(&["/d", "/v:off", "/c", "%AO_LAUNCH%"]));
        assert_eq!(
            cmd.env,
            vec![(
                "AO_LAUNCH".to_string(),
                r#""C:/Program Files/nodejs/codex.CMD" --model "a b" "x&y" "" plain C:\dir\ "C:\my dir\\""#
                    .to_string()
            )]
        );
    }

    #[test]
    fn batch_args_that_cmd_cannot_represent_are_rejected() {
        for (arg, what) in [
            ("say \"hi\"", "a double quote"),
            ("two\nlines", "a line break"),
        ] {
            let err = launch_command(Path::new("x.bat"), &args(&["ok", arg]), Path::new("cmd"))
                .unwrap_err();
            match err {
                ExeError::UnsafeBatchArgument {
                    index, what: got, ..
                } => {
                    assert_eq!(index, 2);
                    assert_eq!(got, what);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }
}
