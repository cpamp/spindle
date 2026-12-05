//! Local and network Git writes (Phases 8c and 8e). Call these on `Git::at_toplevel`, so paths are
//! repo-root-relative. Never forced: when Git refuses, its reason is what the user sees.
use super::changes::{ABSENT, content_hash, is_conflict, is_file_mode, with_paths};
use super::{Git, GitError, MESSAGE_LIMIT, Result, failure};
use crate::platform::process_tree::ProcessTree;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The start of `write_file`'s refusal when the disk copy changed; the frontend offers to overwrite.
pub const FILE_CHANGED: &str = "This file changed on disk since it was opened.";
/// Command lines are limited to 32 767 characters on Windows. Paths beyond this go in another run.
const PATHS_PER_COMMAND: usize = 8000;

const ACTION_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_millis(20);
/// How long to wait for output after Git exits. A process a hook left running can hold the pipes
/// open for as long as it likes, which `Command::output` would wait for.
const OUTPUT_GRACE: Duration = Duration::from_secs(1);

impl Git {
    pub(crate) fn cancellable(mut self, cancellation: Arc<AtomicBool>) -> Self {
        self.cancellation = Some(cancellation);
        self
    }

    /// `--all`: a plain fetch only reaches the checked-out branch's remote, so what it updated would
    /// depend on which worktree of the repository it ran in (D56).
    pub fn fetch(&self) -> Result<()> {
        self.network_action(&["fetch", "--all"])
    }

    pub fn pull(&self) -> Result<()> {
        if self.status(false)?.upstream.is_none() {
            return Err(GitError::Refused(
                "This branch has no upstream. Set its upstream in a terminal before pulling."
                    .into(),
            ));
        }
        // Explicitly disable configured rebase/autostash: pulling only fast-forwards.
        self.network_action(&[
            "-c",
            "merge.autostash=false",
            "-c",
            "rebase.autostash=false",
            "pull",
            "--ff-only",
            "--no-rebase",
        ])
    }

    pub fn push(&self) -> Result<()> {
        let status = self.status(false)?;
        if status.branch.is_none() {
            return Err(GitError::Refused(
                "Can't push a detached HEAD. Switch to a branch first.".into(),
            ));
        }
        if status.upstream.is_some() {
            return self.network_action(&["push"]);
        }
        let output = self.run(&["remote"])?;
        let text = std::str::from_utf8(&output).map_err(|_| GitError::Parse("remote"))?;
        let remotes: Vec<_> = text.lines().collect();
        let remote = if remotes.contains(&"origin") {
            "origin"
        } else if remotes.len() == 1 {
            remotes[0]
        } else {
            return Err(GitError::Refused("This branch has no upstream and no unambiguous remote. Set its upstream in a terminal before pushing.".into()));
        };
        self.network_action(&["push", "-u", "--", remote, "HEAD"])
    }

    fn network_action(&self, args: &[&str]) -> Result<()> {
        self.act(args, None).map(drop).map_err(|error| match error {
            GitError::Failed(reason) => GitError::Failed(format!("{reason}\nIf Git needs credentials or SSH confirmation, run this action once in a terminal, then retry here.")),
            other => other,
        })
    }

    pub fn stage(&self, paths: &[String]) -> Result<()> {
        let paths = self.checked_list(paths)?;
        for chunk in path_chunks(&paths) {
            // After `git mv`, a rename's old name is in neither place, and naming it fails the command.
            let indexed = self.run(&with_paths(&["ls-files", "-z"], chunk))?;
            let known: Vec<&str> = chunk
                .iter()
                .copied()
                .filter(|path| {
                    indexed.split(|b| *b == 0).any(|p| p == path.as_bytes())
                        || std::fs::symlink_metadata(self.root.join(path)).is_ok()
                })
                .collect();
            if !known.is_empty() {
                self.act(&with_paths(&["add"], &known), None)?;
            }
        }
        Ok(())
    }

    /// `reset`, not the plan's `restore --staged` and `rm --cached`: it's the one command that works
    /// with no commits, on a staged file edited since, and on a name neither side has any more.
    pub fn unstage(&self, paths: &[String]) -> Result<()> {
        let paths = self.checked_list(paths)?;
        for chunk in path_chunks(&paths) {
            self.act(&with_paths(&["reset", "-q"], chunk), None)?;
        }
        Ok(())
    }

    /// Everything but conflicts: staging one would mark it resolved, whatever the file contains.
    pub fn stage_all(&self) -> Result<()> {
        let status = self.status(false)?;
        if !status.files.iter().any(|file| is_conflict(&file.status)) {
            self.act(&["add", "-A"], None)?;
            return Ok(());
        }
        let paths: Vec<String> = status
            .files
            .iter()
            .filter(|file| !is_conflict(&file.status) && !file.status.ends_with('.'))
            .flat_map(|file| [Some(file.path.clone()), file.original_path.clone()])
            .flatten()
            .collect();
        if paths.is_empty() {
            return Ok(());
        }
        self.stage(&paths)
    }

    /// Always by name: a bare `git reset` also ends a merge in progress, and resets conflicts.
    pub fn unstage_all(&self) -> Result<()> {
        let status = self.status(false)?;
        let paths: Vec<String> = status
            .files
            .iter()
            .filter(|file| {
                file.status != "?" && !is_conflict(&file.status) && !file.status.starts_with('.')
            })
            .flat_map(|file| [Some(file.path.clone()), file.original_path.clone()])
            .flatten()
            .collect();
        if paths.is_empty() {
            return Ok(());
        }
        self.unstage(&paths)
    }

    /// Stages `text` as the whole of `path`, for staging or unstaging some of a file's lines.
    /// `expected` is the `content_hash` of the index copy the text was worked out from, read the
    /// way `file_sides` reads it; `None` means the index had no copy. Returns the text's hash, the
    /// `expected` of a following change to the same file.
    pub fn set_index_text(&self, path: &str, text: &str, expected: Option<&str>) -> Result<String> {
        self.check_path(path)?;
        let changed = || {
            GitError::Refused(
                "The staged copy of this file changed since it was shown. Nothing was staged; review it again."
                    .into(),
            )
        };
        let listed = self.run(&with_paths(&["ls-files", "-s", "-z"], &[path]))?;
        let mut entry = None;
        for record in listed.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let record = std::str::from_utf8(record).map_err(|_| GitError::Parse("ls-files"))?;
            let (fields, name) = record.split_once('\t').ok_or(GitError::Parse("ls-files"))?;
            if name != path {
                continue;
            }
            let [mode, _, stage] = fields.split(' ').collect::<Vec<_>>()[..] else {
                return Err(GitError::Parse("ls-files"));
            };
            if stage != "0" {
                return Err(GitError::Refused(
                    "Resolve this conflict in an agent or terminal.".into(),
                ));
            }
            entry = Some(mode.to_string());
        }
        if self.filter_on(&[path])?.is_some() {
            return Err(GitError::Refused(
                "This file uses a Git filter, so stage it whole.".into(),
            ));
        }
        let current = match entry {
            Some(_) => Some(content_hash(&self.index_side(path)?.ok_or_else(changed)?)),
            None => None,
        };
        if current.as_deref() != expected {
            return Err(changed());
        }
        let mode = match entry {
            Some(mode) => mode,
            None => self.disk_mode(path),
        };
        if mode == ABSENT || !is_file_mode(&mode) {
            return Err(GitError::Refused(
                "Only regular files can be staged by line.".into(),
            ));
        }
        let path_arg = format!("--path={path}");
        let id = self.act(&["hash-object", "-w", &path_arg, "--stdin"], Some(text))?;
        let id = std::str::from_utf8(&id)
            .map_err(|_| GitError::Parse("hash-object"))?
            .trim();
        let info = format!("{mode},{id},{path}");
        self.act(&["update-index", "--add", "--cacheinfo", &info], None)?;
        Ok(content_hash(text.as_bytes()))
    }

    /// Saves an edit to a file with unstaged changes. `expected` is the `content_hash` of the disk
    /// copy the edit started from; `None` overwrites whatever is there. Returns the new hash.
    pub fn write_file(&self, path: &str, text: &str, expected: Option<&str>) -> Result<String> {
        self.check_path(path)?;
        let listed = !self
            .run(&with_paths(&["diff", "--name-only", "-z"], &[path]))?
            .is_empty();
        if !listed && !self.is_untracked(path)? {
            return Err(GitError::Refused(
                "Only files with unstaged changes can be edited here.".into(),
            ));
        }
        let file = self.root.join(path);
        if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
            return Err(GitError::Refused(
                "This isn't a regular file on disk.".into(),
            ));
        }
        if let Some(expected) = expected
            && content_hash(&std::fs::read(&file)?) != expected
        {
            return Err(GitError::Refused(FILE_CHANGED.into()));
        }
        std::fs::write(&file, text)?;
        Ok(content_hash(text.as_bytes()))
    }

    /// What `git add` would record for a file the index doesn't have yet.
    fn disk_mode(&self, path: &str) -> String {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let executable = std::fs::metadata(self.root.join(path))
                .is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
            let honoured = self
                .run(&["config", "--bool", "core.fileMode"])
                .map(|out| String::from_utf8_lossy(&out).trim() != "false")
                .unwrap_or(true);
            if executable && honoured {
                return "100755".into();
            }
        }
        let _ = path;
        "100644".into()
    }

    /// Returns Git's one-line summary of the new commit.
    pub fn commit(&self, message: &str) -> Result<String> {
        if message.trim().is_empty() {
            return Err(GitError::Refused("Enter a commit message.".into()));
        }
        if message.contains('\0') {
            return Err(GitError::Refused(
                "A commit message can't contain a NUL character.".into(),
            ));
        }
        // On stdin, so a message starting with `-` stays a message.
        let output = self.act(&["commit", "-F", "-"], Some(message))?;
        Ok(String::from_utf8_lossy(&output)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string())
    }

    /// Without `--no-guess`, a remote-only name would create a tracking branch.
    pub fn switch_branch(&self, branch: &str) -> Result<()> {
        self.validate_branch(branch)?;
        self.act(&["switch", "--no-guess", branch], None)?;
        Ok(())
    }

    pub fn create_branch(&self, branch: &str) -> Result<()> {
        self.validate_branch(branch)?;
        self.act(&["switch", "-c", branch], None)?;
        Ok(())
    }

    fn checked_list<'a>(&self, paths: &'a [String]) -> Result<Vec<&'a str>> {
        if paths.is_empty() {
            return Err(GitError::Refused("Choose a file first.".into()));
        }
        paths
            .iter()
            .map(|path| self.check_path(path).map(|()| path.as_str()))
            .collect()
    }

    fn act(&self, args: &[&str], stdin: Option<&str>) -> Result<Vec<u8>> {
        run_action(
            self.action_command(args),
            stdin,
            ACTION_TIMEOUT,
            self.cancellation.as_deref(),
        )
    }

    /// Hooks are the user's own programs, so they keep the user's locale. Nothing parses this text.
    fn action_command(&self, args: &[&str]) -> Command {
        let mut command = Self::command(&self.root, args);
        match std::env::var_os("LC_ALL") {
            Some(locale) => command.env("LC_ALL", locale),
            None => command.env_remove("LC_ALL"),
        };
        command
    }
}

/// Splits paths so that no command line goes over `PATHS_PER_COMMAND` characters of them.
fn path_chunks<'a, 'b>(paths: &'b [&'a str]) -> Vec<&'b [&'a str]> {
    let mut chunks = Vec::new();
    let (mut start, mut length) = (0, 0);
    for (i, path) in paths.iter().enumerate() {
        if i > start && length + path.len() > PATHS_PER_COMMAND {
            chunks.push(&paths[start..i]);
            (start, length) = (i, 0);
        }
        length += path.len() + 1;
    }
    if start < paths.len() {
        chunks.push(&paths[start..]);
    }
    chunks
}

/// Keeps the end of a stream, which is where a failing hook says why.
fn keep_tail(mut pipe: impl Read + Send + 'static) -> (Arc<Mutex<Vec<u8>>>, JoinHandle<()>) {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let shared = kept.clone();
    let reader = std::thread::spawn(move || {
        let mut chunk = [0; 8192];
        while let Ok(count @ 1..) = pipe.read(&mut chunk) {
            let mut kept = shared.lock().unwrap_or_else(PoisonError::into_inner);
            kept.extend_from_slice(&chunk[..count]);
            if kept.len() > 2 * MESSAGE_LIMIT {
                let excess = kept.len() - MESSAGE_LIMIT;
                kept.drain(..excess);
            }
        }
    });
    (kept, reader)
}

/// Waits for the child rather than its output; cancellation and timeout kill its whole process tree.
/// Returns stdout, whose start may be cut off past `MESSAGE_LIMIT`.
fn run_action(
    mut command: Command,
    stdin: Option<&str>,
    timeout: Duration,
    cancellation: Option<&AtomicBool>,
) -> Result<Vec<u8>> {
    let cancelled = || cancellation.is_some_and(|flag| flag.load(Ordering::SeqCst));
    let cancel_error = || {
        GitError::Refused("Git action cancelled. It may have already changed files or remote refs. Any index.lock left behind is reported by Git's next action.".into())
    };
    if cancelled() {
        return Err(cancel_error());
    }
    command
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let tree = ProcessTree::new()?;
    let mut child = command.spawn()?;
    if let Err(e) = tree.adopt_process(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e.into());
    }
    // On a thread: a Git that stops reading mustn't be able to stall the timeout.
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), stdin) {
        let text = text.to_string();
        std::thread::spawn(move || {
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(std::io::Error::other("Git's output pipes are missing").into());
    };
    let (out, out_reader) = keep_tail(stdout);
    let (err, err_reader) = keep_tail(stderr);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancelled() {
            let _ = tree.terminate();
            let _ = child.kill();
            let _ = child.wait();
            return Err(cancel_error());
        }
        if started.elapsed() >= timeout {
            let _ = tree.terminate();
            let _ = child.kill();
            let _ = child.wait();
            return Err(GitError::Refused(format!(
                "Git was still running after {} minutes, so it was stopped. It can leave index.lock behind; Git's next error explains that.",
                timeout.as_secs() / 60
            )));
        }
        std::thread::sleep(POLL);
    };
    tree.release()?;
    let exited = Instant::now();
    while !(out_reader.is_finished() && err_reader.is_finished()) && exited.elapsed() < OUTPUT_GRACE
    {
        std::thread::sleep(POLL);
    }
    let take = |kept: &Mutex<Vec<u8>>| {
        std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner))
    };
    let (stdout, stderr) = (take(&out), take(&err));
    if status.success() {
        Ok(stdout)
    } else {
        Err(failure(&stdout, &stderr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    struct Repo(PathBuf);

    impl Repo {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("ao git actions {}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let repo = Self(dir);
            repo.git(&["init", "--initial-branch=main"]);
            repo.git(&["config", "user.name", "Test"]);
            repo.git(&["config", "user.email", "test@example.invalid"]);
            repo.git(&["config", "commit.gpgsign", "false"]);
            std::fs::write(repo.0.join("file.txt"), "one\n").unwrap();
            repo.git(&["add", "."]);
            repo
        }
        fn git(&self, args: &[&str]) {
            Git::run_at(&self.0, args).unwrap();
        }
        fn hook(&self, script: &str) {
            let path = self.0.join(".git/hooks/pre-commit");
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        fn commit(&self, timeout: Duration) -> Result<Vec<u8>> {
            run_action(
                Git::command(&self.0, &["commit", "-F", "-"]),
                Some("message"),
                timeout,
                None,
            )
        }
        fn exists(&self, name: &str) -> bool {
            Path::new(&self.0).join(name).exists()
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn path_chunks_keep_command_lines_short_and_lose_nothing() {
        let long = "x".repeat(3000);
        let paths: Vec<&str> = vec![&long; 7];
        let chunks = path_chunks(&paths);
        assert_eq!(
            chunks.iter().map(|c| c.len()).collect::<Vec<_>>(),
            [2, 2, 2, 1]
        );
        assert_eq!(chunks.concat(), paths);
        // One path longer than the limit still goes, alone.
        let huge = "y".repeat(PATHS_PER_COMMAND + 1);
        assert_eq!(path_chunks(&[&huge, "a"]), [&[&huge[..]][..], &["a"][..]]);
        assert!(path_chunks(&[]).is_empty());
    }

    #[test]
    fn the_timeout_kills_git_and_what_its_hook_started() {
        let repo = Repo::new();
        // Not a pid check, which wouldn't mean the same thing under MSYS on Windows.
        repo.hook("(sleep 3; touch survived) &\nsleep 60");
        let started = Instant::now();
        let error = repo.commit(Duration::from_secs(1)).unwrap_err().to_string();
        assert!(error.contains("was stopped"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_secs(3));
        assert!(!repo.exists("survived"));
    }

    #[test]
    fn a_process_a_hook_leaves_running_neither_delays_the_action_nor_dies() {
        let repo = Repo::new();
        // It holds stdout and stderr open, which is what makes `Command::output` hang.
        repo.hook("(sleep 3; touch survived) &");
        let started = Instant::now();
        let output = repo.commit(Duration::from_secs(60)).unwrap();
        assert!(String::from_utf8_lossy(&output).contains("message"));
        assert!(started.elapsed() < Duration::from_secs(3));
        let until = Instant::now() + Duration::from_secs(15);
        while !repo.exists("survived") {
            assert!(Instant::now() < until, "the hook's process was killed");
            std::thread::sleep(POLL);
        }
    }

    #[test]
    fn a_failing_hook_keeps_the_end_of_a_long_reason() {
        let repo = Repo::new();
        repo.hook(
            "i=0; while [ $i -lt 2000 ]; do echo 'line of output from a noisy tool, repeated'; i=$((i+1)); done\necho 'the real reason' >&2\nexit 1",
        );
        let error = repo
            .commit(Duration::from_secs(60))
            .unwrap_err()
            .to_string();
        assert!(error.ends_with("the real reason"), "{}", &error[..80]);
        assert!(error.len() <= MESSAGE_LIMIT + "Git: ".len());
    }

    #[test]
    fn actions_give_hooks_the_users_locale_and_reads_stay_in_c() {
        let git = Git {
            root: ".".into(),
            cancellation: None,
        };
        let setting = |command: &Command| {
            command
                .get_envs()
                .find(|(key, _)| *key == "LC_ALL")
                .and_then(|(_, value)| value.map(|v| v.to_os_string()))
        };
        assert_eq!(
            setting(&Git::command(Path::new("."), &["status"])),
            Some("C".into())
        );
        assert_eq!(
            setting(&git.action_command(&["commit"])),
            std::env::var_os("LC_ALL")
        );
    }
}
