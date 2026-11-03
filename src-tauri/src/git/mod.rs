//! The only Git process boundary. No shell or terminal output parsing. Reads run no hooks; `commit`
//! `switch` and `push` (`actions.rs`) run the user's Git hooks, deliberately.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub mod actions;
pub mod changes;

/// The most of Git's output kept for an error message. A hook's reason is usually at its end.
const MESSAGE_LIMIT: usize = 16 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("Could not run Git. Install Git and make it available on PATH: {0}")]
    Io(#[from] std::io::Error),
    #[error("Git: {0}")]
    Failed(String),
    #[error("Git returned invalid {0} output.")]
    Parse(&'static str),
    /// Refused before running Git; the text is complete on its own.
    #[error("{0}")]
    Refused(String),
}
type Result<T> = std::result::Result<T, GitError>;

#[derive(Debug, Clone)]
pub struct Git {
    root: PathBuf,
    cancellation: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub main: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
    pub missing: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub status: String,
    pub path: String,
    pub original_path: Option<String>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    pub files: Vec<ChangedFile>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub branches: Vec<String>,
    pub current_branch: Option<String>,
    pub worktrees: Vec<Worktree>,
    pub default_location: String,
}

impl Git {
    /// Low-level argument-array boundary, also used to prepare real integration-test repos.
    pub fn run_at(path: &Path, args: &[&str]) -> Result<Vec<u8>> {
        let output = Self::output(path, args)?;
        Self::checked(output)
    }
    fn output(path: &Path, args: &[&str]) -> Result<Output> {
        Ok(Self::command(path, args).output()?)
    }
    fn command(path: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command
            .current_dir(path)
            .args(args)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0");
        // An app launched from a Git-aware shell must still operate on the selected repo.
        for key in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        ] {
            command.env_remove(key);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        command
    }
    fn checked(output: Output) -> Result<Vec<u8>> {
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(failure(&output.stdout, &output.stderr))
        }
    }
    pub fn detect(path: &Path) -> Result<Option<Self>> {
        let result = Self::output(path, &["rev-parse", "--git-dir"])?;
        if !result.status.success() {
            let message = String::from_utf8_lossy(&result.stderr);
            if message.contains("not a git repository") {
                return Ok(None);
            }
            Self::checked(result)?;
        }
        Ok(Some(Self {
            root: path.into(),
            cancellation: None,
        }))
    }
    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        Self::run_at(&self.root, args)
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// The same repository, run from the top of its work tree. A workspace can be a subfolder.
    pub fn at_toplevel(&self) -> Result<Self> {
        let bytes = self.run(&["rev-parse", "--show-toplevel"])?;
        let path = std::str::from_utf8(&bytes)
            .map_err(|_| GitError::Parse("toplevel (non-UTF-8 path)"))?;
        Ok(Self {
            root: path.trim_end_matches(['\r', '\n']).into(),
            cancellation: self.cancellation.clone(),
        })
    }
    pub fn branches(&self) -> Result<Vec<String>> {
        let bytes = self.run(&[
            "for-each-ref",
            "--format=%(refname:lstrip=2)",
            "refs/heads/",
        ])?;
        Ok(String::from_utf8_lossy(&bytes)
            .lines()
            .map(String::from)
            .collect())
    }
    pub fn current_branch(&self) -> Result<Option<String>> {
        let output = Self::output(&self.root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        let bytes = Self::checked(output)?;
        Ok(Some(String::from_utf8_lossy(&bytes).trim().into()))
    }
    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        let mut entries =
            parse_worktrees(&self.run(&["worktree", "list", "--porcelain", "-z"])?)?;
        for entry in &mut entries {
            entry.missing = !Path::new(&entry.path).is_dir();
        }
        Ok(entries)
    }
    pub fn default_location(&self) -> Result<PathBuf> {
        let main = self
            .worktrees()?
            .into_iter()
            .next()
            .ok_or(GitError::Parse("worktree"))?;
        let mut path = PathBuf::from(main.path).into_os_string();
        path.push(".worktrees");
        Ok(path.into())
    }
    pub fn validate_branch(&self, branch: &str) -> Result<()> {
        // --branch permits @{-1}; reject shorthand and option-like input explicitly.
        if branch.starts_with('-') || branch.contains("@{") || branch.is_empty() || branch == "HEAD"
        {
            return Err(GitError::Failed(
                "Enter a literal branch name (not HEAD or a checkout shorthand).".into(),
            ));
        }
        self.run(&["check-ref-format", "--branch", branch])?;
        Ok(())
    }
    pub fn add(
        &self,
        path: &str,
        branch: &str,
        new_branch: bool,
        base_branch: Option<&str>,
    ) -> Result<()> {
        self.validate_branch(branch)?;
        if !new_branch && !self.branches()?.iter().any(|b| b == branch) {
            return Err(GitError::Failed("Choose an existing local branch.".into()));
        }
        if let Some(base) = base_branch {
            self.validate_branch(base)?;
            if !new_branch || !self.branches()?.iter().any(|b| b == base) {
                return Err(GitError::Failed(
                    "Choose an existing local starting branch for the new branch.".into(),
                ));
            }
        }
        let base_ref = base_branch.map(|base| format!("refs/heads/{base}"));
        let mut args = vec!["worktree", "add"];
        if new_branch {
            args.extend(["-b", branch]);
        }
        args.extend(["--", path]);
        if !new_branch {
            args.push(branch);
        } else if let Some(base) = base_ref.as_deref() {
            args.push(base);
        }
        self.run(&args)?;
        Ok(())
    }
    pub fn status(&self, include_ignored: bool) -> Result<Status> {
        let mut args = vec![
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ];
        if include_ignored {
            args.push("--ignored=matching");
        }
        parse_status(&self.run(&args)?)
    }
    pub fn remove(&self, path: &str, confirmed: bool) -> Result<()> {
        let mut args = vec!["worktree", "remove"];
        if confirmed {
            args.push("--force");
        }
        args.extend(["--", path]);
        self.run(&args)?;
        Ok(())
    }
    pub fn delete_branch(&self, branch: &str, confirmed_unmerged: bool) -> Result<()> {
        self.validate_branch(branch)?;
        self.run(&[
            "branch",
            if confirmed_unmerged { "-D" } else { "-d" },
            "--",
            branch,
        ])?;
        Ok(())
    }
    pub fn prune(&self) -> Result<()> {
        self.run(&["worktree", "prune", "--expire", "now"])?;
        Ok(())
    }
}

/// `git commit` with nothing staged explains itself on stdout, with nothing on stderr.
fn failure(stdout: &[u8], stderr: &[u8]) -> GitError {
    let text = |bytes: &[u8]| {
        let tail = &bytes[bytes.len().saturating_sub(MESSAGE_LIMIT)..];
        String::from_utf8_lossy(tail).trim().to_string()
    };
    let message = Some(text(stderr))
        .filter(|message| !message.is_empty())
        .unwrap_or_else(|| text(stdout));
    GitError::Failed(if message.is_empty() {
        "It stopped without giving a reason.".into()
    } else {
        message
    })
}

/// A flat portable directory name. Distinct branches may collide; creation refuses overwrite.
pub fn branch_slug(branch: &str) -> String {
    let slug: String = branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    // Prefix avoids Windows reserved names (CON, AUX, NUL...) and empty/dot names.
    format!("branch-{slug}")
}

pub fn same_path(a: &str, b: &str) -> bool {
    let normalize = |p: &str| {
        let path = Path::new(p)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(p));
        let value = path.to_string_lossy().into_owned();
        #[cfg(windows)]
        let value = value
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
            .to_lowercase();
        value
    };
    normalize(a) == normalize(b)
}

pub fn parse_worktrees(bytes: &[u8]) -> Result<Vec<Worktree>> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| GitError::Parse("worktree (non-UTF-8 path)"))?;
    let mut result = Vec::new();
    let mut current: Option<Worktree> = None;
    for field in text.split('\0') {
        if field.is_empty() {
            if let Some(entry) = current.take() {
                result.push(entry);
            }
        } else if let Some(path) = field.strip_prefix("worktree ") {
            current = Some(Worktree {
                path: path.into(),
                branch: None,
                head: None,
                main: result.is_empty(),
                bare: false,
                locked: false,
                prunable: false,
                missing: false,
            });
        } else if let Some(entry) = current.as_mut() {
            if let Some(branch) = field.strip_prefix("branch refs/heads/") {
                entry.branch = Some(branch.into());
            } else if let Some(head) = field.strip_prefix("HEAD ") {
                entry.head = Some(head.into());
            } else if field == "bare" {
                entry.bare = true;
            } else if field == "locked" || field.starts_with("locked ") {
                entry.locked = true;
            } else if field == "prunable" || field.starts_with("prunable ") {
                entry.prunable = true;
            }
        }
    }
    if let Some(entry) = current {
        result.push(entry);
    }
    if result.is_empty() {
        return Err(GitError::Parse("worktree"));
    }
    Ok(result)
}

pub fn parse_status(bytes: &[u8]) -> Result<Status> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| GitError::Parse("status (non-UTF-8 path)"))?;
    let mut result = Status::default();
    let mut records = text.split('\0').filter(|s| !s.is_empty());
    while let Some(record) = records.next() {
        if let Some(value) = record.strip_prefix("# branch.head ") {
            result.branch = (value != "(detached)").then(|| value.into());
        } else if let Some(value) = record.strip_prefix("# branch.oid ") {
            result.head = (value != "(initial)").then(|| value.into());
        } else if let Some(value) = record.strip_prefix("# branch.upstream ") {
            result.upstream = Some(value.into());
        } else if let Some(value) = record.strip_prefix("# branch.ab ") {
            let (a, b) = value.split_once(' ').ok_or(GitError::Parse("status"))?;
            result.ahead = Some(
                a.trim_start_matches('+')
                    .parse()
                    .map_err(|_| GitError::Parse("status"))?,
            );
            result.behind = Some(
                b.trim_start_matches('-')
                    .parse()
                    .map_err(|_| GitError::Parse("status"))?,
            );
        } else if record.starts_with('#') {
            continue;
        } else {
            let count = match record.as_bytes().first() {
                Some(b'1') => 9,
                Some(b'2') => 10,
                Some(b'u') => 11,
                Some(b'?') | Some(b'!') => 2,
                _ => return Err(GitError::Parse("status")),
            };
            let fields: Vec<_> = record.splitn(count, ' ').collect();
            if fields.len() != count {
                return Err(GitError::Parse("status"));
            }
            let original_path = if record.starts_with('2') {
                Some(records.next().ok_or(GitError::Parse("rename"))?.into())
            } else {
                None
            };
            result.files.push(ChangedFile {
                status: if count == 2 { fields[0] } else { fields[1] }.into(),
                path: fields[count - 1].into(),
                original_path,
            });
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_repo_redirecting_variable_is_removed() {
        let command = Git::command(Path::new("."), &["status"]);
        let removed: Vec<_> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(key, _)| key.to_string_lossy().to_uppercase())
            .collect();
        for key in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        ] {
            assert!(removed.iter().any(|k| k == key), "{key} stays set");
        }
    }
    #[test]
    fn a_failure_explains_itself_from_whichever_stream_has_text() {
        let message = |stdout: &[u8], stderr: &[u8]| failure(stdout, stderr).to_string();
        assert_eq!(message(b"nothing staged\n", b""), "Git: nothing staged");
        assert_eq!(message(b"ignored", b" hook failed\n"), "Git: hook failed");
        assert!(message(b"", b"").contains("without giving a reason"));
        let long = [b"x".repeat(MESSAGE_LIMIT), b"the reason".to_vec()].concat();
        let kept = message(b"", &long);
        assert!(kept.ends_with("the reason"));
        assert!(kept.len() <= MESSAGE_LIMIT + "Git: ".len());
    }
    #[test]
    fn captured_git_243_porcelain_fixtures() {
        let status = include_str!("fixtures/status-v2.txt").replace("\\0\n", "\0");
        let status = parse_status(status.as_bytes()).unwrap();
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!((status.ahead, status.behind), (Some(1), Some(0)));
        assert_eq!(status.files.len(), 3);
        assert!(
            status
                .files
                .iter()
                .any(|f| f.original_path.as_deref() == Some("old name.txt"))
        );
        assert!(status.files.iter().any(|f| f.path == "untracked ü.txt"));
        let trees = include_str!("fixtures/worktrees.txt").replace("\\0\n", "\0");
        let trees = parse_worktrees(trees.as_bytes()).unwrap();
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[1].branch.as_deref(), Some("feature/slash"));
        assert!(trees[1].locked);
    }

    #[test]
    fn parses_all_status_record_kinds_and_literal_names() {
        let status = parse_status(b"# branch.oid abc\0# branch.head feature/slash\0# branch.upstream origin/main\0# branch.ab +2 -3\x001 .M N... 100644 100644 100644 abc abc file with space\x002 R. N... 100644 100644 100644 abc abc R100 new\nname\0old\tname\0u UU N... 100644 100644 100644 100644 a b c conflict\0? untracked\0! ignored\0").unwrap();
        assert_eq!((status.ahead, status.behind), (Some(2), Some(3)));
        assert_eq!(status.files.len(), 5);
        assert_eq!(status.files[1].original_path.as_deref(), Some("old\tname"));
        assert_eq!(status.files[1].path, "new\nname");
        assert_eq!(status.files[2].status, "UU");
        assert!(parse_status(b"2 broken\0").is_err());
    }
    #[test]
    fn parses_detached_unborn_and_worktree_flags() {
        assert_eq!(
            parse_status(b"# branch.head (detached)\0").unwrap().branch,
            None
        );
        assert_eq!(
            parse_status(b"# branch.oid (initial)\0# branch.head main\0")
                .unwrap()
                .head,
            None
        );
        let entries = parse_worktrees(b"worktree C:/my repo\0HEAD abc\0branch refs/heads/main\0\0worktree C:/other\0HEAD abc\0detached\0locked reason\0prunable reason\0\0").unwrap();
        assert!(entries[0].main);
        assert!(entries[1].locked && entries[1].prunable && !entries[1].main);
        assert_eq!(entries[1].branch, None);
    }
}
