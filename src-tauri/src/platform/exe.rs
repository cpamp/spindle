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
///
/// Arguments cmd.exe can't carry (`"`, line breaks) are still possible for npm's `.cmd` shims:
/// the shim is read and the program it wraps (usually `node <script>`) is run directly instead
/// (D71). `path_env` is the child's PATH, for finding `node`.
pub fn launch_command(
    program: &Path,
    args: &[String],
    comspec: &Path,
    path_env: Option<&OsStr>,
) -> Result<LaunchCommand, ExeError> {
    if !is_batch_file(program) {
        return Ok(LaunchCommand {
            program: program.to_path_buf(),
            args: args.to_vec(),
            env: Vec::new(),
        });
    }
    let line = match batch_command_line(program, args) {
        Ok(line) => line,
        Err(e) => {
            return match npm_shim_target(program, path_env) {
                Some(mut target) => {
                    tracing::info!(shim = %program.display(), program = %target.program.display(),
                        "running the npm shim's target directly for arguments cmd.exe can't carry");
                    target.args.extend_from_slice(args);
                    Ok(target)
                }
                None => Err(e),
            };
        }
    };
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

/// Largest shim file that is read; npm's are a few hundred bytes.
const SHIM_MAX: u64 = 16 * 1024;

/// The program and leading arguments an npm `cmd-shim` runs, if `shim` is one: its last line
/// that forwards `%*` names them, with `%dp0%` (the shim's folder) and `%_prog%` (`node.exe`
/// beside the shim, else `node` on PATH) as the only variables. Anything else is not a shim we
/// can run safely without cmd.exe, so `None`.
pub fn npm_shim_target(shim: &Path, path_env: Option<&OsStr>) -> Option<LaunchCommand> {
    use std::io::Read;
    let dir = shim.parent()?;
    let mut text = String::new();
    std::fs::File::open(shim)
        .ok()?
        .take(SHIM_MAX)
        .read_to_string(&mut text)
        .ok()?;
    let line = text.lines().rev().find(|l| l.contains("%*"))?;
    let before = &line[..line.find("%*")?];
    let tokens = shim_tokens(before)?;
    // The command is whatever follows the last unquoted `&` (npm's `… & "%_prog%" "…" %*`).
    let start = tokens
        .iter()
        .rposition(|(t, quoted)| !quoted && t == "&")
        .map_or(0, |i| i + 1);
    let mut words = Vec::new();
    for (token, quoted) in &tokens[start..] {
        if !quoted && token.contains(['&', '|', '<', '>', '(', ')', '^']) {
            return None;
        }
        words.push(expand_shim_word(token, dir, path_env)?);
    }
    let (program, rest) = words.split_first()?;
    let program = PathBuf::from(program);
    if !is_launchable(&program) || is_batch_file(&program) {
        return None;
    }
    if rest.iter().any(|a| !Path::new(a).is_file()) {
        return None;
    }
    Some(LaunchCommand {
        program,
        args: rest.to_vec(),
        env: Vec::new(),
    })
}

/// Splits on whitespace, keeping `"…"` together; each token says whether it was quoted.
fn shim_tokens(text: &str) -> Option<Vec<(String, bool)>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let token: String = chars.by_ref().take_while(|&c| c != '"').collect();
            tokens.push((token, true));
        } else {
            let mut token = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                token.push(c);
                chars.next();
            }
            tokens.push((token, false));
        }
    }
    Some(tokens)
}

fn expand_shim_word(word: &str, dir: &Path, path_env: Option<&OsStr>) -> Option<String> {
    if word.eq_ignore_ascii_case("%_prog%") || word.eq_ignore_ascii_case("node") {
        let local = dir.join("node.exe");
        let node = if local.is_file() {
            local
        } else {
            resolve("node", dir, path_env).ok()?
        };
        return Some(node.to_string_lossy().into_owned());
    }
    let mut folder = dir.to_string_lossy().into_owned();
    folder.push(std::path::MAIN_SEPARATOR);
    let expanded = ["%dp0%", "%~dp0"]
        .iter()
        .fold(word.to_string(), |w, v| replace_ignore_case(&w, v, &folder));
    if expanded.contains('%') {
        return None;
    }
    // Shims use `\`; keep it portable (Windows accepts either).
    Some(expanded.replace('\\', std::path::MAIN_SEPARATOR_STR))
}

fn replace_ignore_case(text: &str, from: &str, to: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in lower.match_indices(&from.to_ascii_lowercase()) {
        out.push_str(&text[last..i]);
        out.push_str(to);
        last = i + from.len();
    }
    out.push_str(&text[last..]);
    out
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
            None,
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
            None,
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
            let err = launch_command(
                Path::new("x.bat"),
                &args(&["ok", arg]),
                Path::new("cmd"),
                None,
            )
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

    /// What npm's cmd-shim writes for a JS bin (codex, claude), and for a native one.
    const NODE_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
    const NATIVE_SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\"%dp0%\\node_modules\\tool\\bin\\tool.exe\"   %*\r\n";

    fn shim_dir(name: &str, shim: &str, files: &[&str]) -> PathBuf {
        let dir = temp_dir(name);
        fs::write(dir.join("codex.cmd"), shim).unwrap();
        for file in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            make_executable(&path);
        }
        dir
    }

    #[test]
    fn npm_shims_run_their_target_for_arguments_cmd_cannot_carry() {
        let dir = shim_dir(
            "shim-node",
            NODE_SHIM,
            &["node.exe", "node_modules/@openai/codex/bin/codex.js"],
        );
        let prompt = "line 1\nline \"2\" with % ^ & | < > ! and 'quotes'";
        let cmd = launch_command(
            &dir.join("codex.cmd"),
            &args(&["--no-daemon", "--", prompt]),
            Path::new("cmd.exe"),
            None,
        )
        .unwrap();
        assert_eq!(cmd.program, dir.join("node.exe"));
        assert_eq!(
            Path::new(&cmd.args[0]).canonicalize().unwrap(),
            dir.join("node_modules/@openai/codex/bin/codex.js")
                .canonicalize()
                .unwrap()
        );
        assert_eq!(cmd.args[1..], args(&["--no-daemon", "--", prompt]));
        assert!(cmd.env.is_empty());
        // Ordinary arguments still go through cmd.exe, as before.
        let plain = launch_command(
            &dir.join("codex.cmd"),
            &args(&["--no-daemon"]),
            Path::new("cmd.exe"),
            None,
        )
        .unwrap();
        assert_eq!(plain.program, Path::new("cmd.exe"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shims_find_node_on_path_or_run_native_targets() {
        let bin = temp_dir("shim-path-node");
        make_executable(&bin.join(if cfg!(windows) { "node.exe" } else { "node" }));
        let dir = shim_dir(
            "shim-no-local-node",
            NODE_SHIM,
            &["node_modules/@openai/codex/bin/codex.js"],
        );
        let path = std::env::join_paths([&bin]).unwrap();
        let target = npm_shim_target(&dir.join("codex.cmd"), Some(&path)).unwrap();
        assert_eq!(target.program.parent().unwrap(), bin);
        assert!(npm_shim_target(&dir.join("codex.cmd"), Some(OsStr::new(""))).is_none());

        let native = shim_dir(
            "shim-native",
            NATIVE_SHIM,
            &["node_modules/tool/bin/tool.exe"],
        );
        let target = npm_shim_target(&native.join("codex.cmd"), None).unwrap();
        assert!(target.program.ends_with("tool.exe"));
        assert!(target.args.is_empty());
        for dir in [bin, dir, native] {
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn other_batch_files_are_not_guessed_at() {
        for (name, body) in [
            ("shim-env", "@echo off\r\n\"%dp0%\\%TOOL%.exe\" %*\r\n"),
            ("shim-pipe", "@echo off\r\nnode.exe x.js | more %*\r\n"),
            ("shim-none", "@echo off\r\necho hi\r\n"),
            // The script it names doesn't exist.
            ("shim-missing", NODE_SHIM),
        ] {
            let dir = shim_dir(name, body, &["node.exe"]);
            assert!(
                npm_shim_target(&dir.join("codex.cmd"), None).is_none(),
                "{name}"
            );
            let err = launch_command(
                &dir.join("codex.cmd"),
                &args(&["two\nlines"]),
                Path::new("cmd.exe"),
                None,
            )
            .unwrap_err();
            assert!(
                matches!(err, ExeError::UnsafeBatchArgument { .. }),
                "{name}"
            );
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
