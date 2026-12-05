//! What changed in a work tree (Phase 8). Everything comes from Git and nothing is saved. Call
//! these on `Git::at_toplevel`, so paths are repo-root-relative.
use super::{ChangedFile, Git, GitError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path};
use std::process::{Command, ExitStatus, Stdio};

const PATCH_LIMIT: usize = 1024 * 1024;
const SIDE_LIMIT: usize = 1024 * 1024;
/// `diff -U0` output is read whole, and at most both sides and a header per hunk fit well under this.
const HUNK_OUTPUT_LIMIT: usize = 8 * 1024 * 1024;
const HUNK_LIMIT: usize = 20_000;
const FILE_LIMIT: usize = 2000;
const STDERR_LIMIT: u64 = 16 * 1024;
/// Readable Unicode paths in patch headers. Only the display text changes.
const DIFF: [&str; 6] = [
    "-c",
    "core.quotepath=off",
    "diff",
    "--no-ext-diff",
    "--no-color",
    "-M",
];

/// Which of a file's two diffs: HEAD to the index, or the index to the work tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Staged,
    Unstaged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// Staged: `A`, `M`, `D`, `R`, `C`, `T`. Unstaged: `M`, `D`, `T`, `A` and `R` (intent to
    /// add), `U` for a conflict, `?` for untracked.
    pub status: String,
    pub path: String,
    pub original_path: Option<String>,
    /// Absent for binary and untracked files.
    pub added: Option<u64>,
    pub deleted: Option<u64>,
    pub binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChanges {
    /// Absolute work-tree root; file paths below are relative to it, even for subfolder workspaces.
    pub repo_root: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    /// HEAD to the index. At most `FILE_LIMIT`; `total_staged` says how many there were.
    pub staged: Vec<FileChange>,
    pub total_staged: usize,
    /// The index to the work tree, untracked files and conflicts. Likewise limited.
    pub unstaged: Vec<FileChange>,
    pub total_unstaged: usize,
    /// Any unresolved conflict, from all of `git status`.
    pub conflicts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePatch {
    /// For display only: lossy-decoded, and never written back or used as a path.
    pub patch: String,
    pub truncated: bool,
}

/// Both sides of a file for the highlighted view, or why Git output has to stand in for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileSides {
    Available {
        base: String,
        current: String,
        /// Empty when a side is empty: all of the other side is the change.
        hunks: Vec<Hunk>,
        /// `content_hash` of each side as read, so a write can tell it's still what was shown.
        /// Absent when that side doesn't exist (an untracked file has no index side).
        base_hash: Option<String>,
        current_hash: Option<String>,
    },
    Unavailable {
        reason: String,
    },
}

/// A changed range from `git diff -U0`, in lines from 1. With no lines, it's the line it follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub base_start: u32,
    pub base_lines: u32,
    pub current_start: u32,
    pub current_lines: u32,
}

impl FileSides {
    fn unavailable(reason: &str) -> Self {
        Self::Unavailable {
            reason: reason.into(),
        }
    }
}

impl Git {
    pub fn changes(&self) -> Result<WorkspaceChanges> {
        let status = self.status(false)?;
        let base = self.head_or_empty_tree()?;
        let staged_counts = parse_numstat(&self.run(&[
            "diff",
            "--cached",
            "--numstat",
            "-z",
            "--no-ext-diff",
            "-M",
            &base,
        ])?)?;
        let unstaged_counts =
            parse_numstat(&self.run(&["diff", "--numstat", "-z", "--no-ext-diff", "-M"])?)?;
        let (mut staged, mut unstaged) =
            split_changes(&status.files, &staged_counts, &unstaged_counts);
        let (total_staged, total_unstaged) = (staged.len(), unstaged.len());
        staged.truncate(FILE_LIMIT);
        unstaged.truncate(FILE_LIMIT);
        let conflicts = status.files.iter().any(|file| is_conflict(&file.status));
        Ok(WorkspaceChanges {
            repo_root: self.root.to_str().ok_or(GitError::Parse("path"))?.into(),
            branch: status.branch,
            head: status.head,
            upstream: status.upstream,
            ahead: status.ahead,
            behind: status.behind,
            staged,
            total_staged,
            unstaged,
            total_unstaged,
            conflicts,
        })
    }

    /// `original_path` is needed for renames: given only the new path, Git reports an addition.
    pub fn file_patch(
        &self,
        path: &str,
        original_path: Option<&str>,
        side: Side,
    ) -> Result<FilePatch> {
        let paths = self.checked_paths(path, original_path)?;
        let base = self.head_or_empty_tree()?;
        let mut args = DIFF.to_vec();
        if side == Side::Staged {
            args.extend(["--cached", &base]);
        }
        let diff = capped(
            Self::command(&self.root, &with_paths(&args, &paths)),
            PATCH_LIMIT,
        )?;
        if !diff.truncated && !diff.status.success() {
            return Err(diff.failure());
        }
        if diff.stdout.is_empty() && side == Side::Unstaged && self.is_untracked(path)? {
            return self.untracked_patch(path);
        }
        Ok(diff.into_patch())
    }

    /// Only what Git reports as changed is read, as with `file_patch`, so the frontend can't use
    /// this to read ignored files or anything under `.git`, whatever path it sends. Staged reads
    /// HEAD and the index; unstaged reads the index and the disk.
    pub fn file_sides(
        &self,
        path: &str,
        original_path: Option<&str>,
        side: Side,
    ) -> Result<FileSides> {
        let paths = self.checked_paths(path, original_path)?;
        let base = self.head_or_empty_tree()?;
        let mut raw = vec!["diff"];
        if side == Side::Staged {
            raw.push("--cached");
        }
        raw.extend(["--raw", "-z", "--no-abbrev", "--no-ext-diff", "-M"]);
        if side == Side::Staged {
            raw.push(&base);
        }
        let listed = parse_raw(&self.run(&with_paths(&raw, &paths))?)?;
        let (old_mode, new_mode, base_path) = match listed.into_iter().find(|f| f.path == path) {
            Some(file) if file.status == "U" => {
                return Ok(FileSides::unavailable(
                    "Resolve this conflict in an agent or terminal.",
                ));
            }
            Some(file) => (
                file.old_mode,
                file.new_mode,
                file.original_path.unwrap_or_else(|| path.into()),
            ),
            None if side == Side::Unstaged && self.is_untracked(path)? => {
                (ABSENT.into(), REGULAR.into(), path.into())
            }
            None => {
                return Ok(FileSides::unavailable(
                    "Git has no changes to show for this file.",
                ));
            }
        };
        if !is_file_mode(&old_mode) || !is_file_mode(&new_mode) {
            return Ok(FileSides::unavailable(
                "Symlinks and submodules have no highlighted view.",
            ));
        }
        // Checked before `cat-file --filters`, because a smudge step could go to the network.
        if let Some(filter) = self.filter_on(&paths)? {
            return Ok(FileSides::Unavailable {
                reason: format!("This file uses a Git filter ({filter})."),
            });
        }
        let base_bytes = if old_mode == ABSENT {
            Some(Vec::new())
        } else {
            match side {
                Side::Staged => self.blob_side(&base, &base_path)?,
                Side::Unstaged => self.index_side(path)?,
            }
        };
        let current_bytes = if new_mode == ABSENT {
            Some(Vec::new())
        } else if side == Side::Staged {
            self.index_side(path)?
        } else {
            match self.disk_side(path)? {
                DiskSide::Read(bytes) => bytes,
                DiskSide::NotAFile => {
                    return Ok(FileSides::unavailable("This isn't a regular file on disk."));
                }
            }
        };
        let (Some(base_bytes), Some(current_bytes)) = (base_bytes, current_bytes) else {
            return Ok(FileSides::unavailable("This file is over 1 MiB."));
        };
        let base_hash = (old_mode != ABSENT).then(|| content_hash(&base_bytes));
        let current_hash = (new_mode != ABSENT).then(|| content_hash(&current_bytes));
        let (base_text, current_text) = match (side_text(base_bytes), side_text(current_bytes)) {
            (Ok(base_text), Ok(current_text)) => (base_text, current_text),
            (Err(reason), _) | (_, Err(reason)) => return Ok(FileSides::unavailable(reason)),
        };
        // CodeMirror splits on any line ending, so it would show these as having no changes.
        if normalized_lines(&base_text) == normalized_lines(&current_text) {
            return Ok(FileSides::unavailable(
                "No text changed, only the file's name, mode or line endings.",
            ));
        }
        // With one side empty, all of the other side is the change.
        let hunks = if base_text.is_empty() || current_text.is_empty() {
            Vec::new()
        } else {
            // CodeMirror counts a lone CR as a line break and Git doesn't, so their lines disagree.
            if has_lone_cr(&base_text) || has_lone_cr(&current_text) {
                return Ok(FileSides::unavailable(
                    "This file has line endings that Git and the highlighted view count differently.",
                ));
            }
            // Only a real rename takes both paths, or Git would report a deletion and an addition.
            let compared: &[&str] = if base_path == path {
                &[path]
            } else {
                &[path, &base_path]
            };
            let against: &[&str] = match side {
                Side::Staged => &["--cached", &base],
                Side::Unstaged => &[],
            };
            let Some(hunks) = self.hunks(against, compared)? else {
                return Ok(FileSides::unavailable(
                    "Too much changed for the highlighted view.",
                ));
            };
            if hunks.is_empty() {
                return Ok(FileSides::unavailable(
                    "Git doesn't show this file as text.",
                ));
            }
            hunks
        };
        Ok(FileSides::Available {
            base: base_text,
            current: current_text,
            hunks,
            base_hash,
            current_hash,
        })
    }

    /// `None` when there are too many to show. The highlighted view takes its changes from these,
    /// so that it agrees with Git and never has to work them out on the UI thread (D48). A
    /// `textconv` or `diff.interHunkContext` would give lines that aren't in the file.
    fn hunks(&self, against: &[&str], paths: &[&str]) -> Result<Option<Vec<Hunk>>> {
        let mut args = DIFF.to_vec();
        args.extend(["--no-textconv", "-U0", "--inter-hunk-context=0"]);
        args.extend_from_slice(against);
        let diff = capped(
            Self::command(&self.root, &with_paths(&args, paths)),
            HUNK_OUTPUT_LIMIT,
        )?;
        if diff.truncated {
            return Ok(None);
        }
        if !diff.status.success() {
            return Err(diff.failure());
        }
        let hunks = parse_hunks(&diff.stdout)?;
        Ok((hunks.len() <= HUNK_LIMIT).then_some(hunks))
    }

    fn checked_paths<'a>(
        &self,
        path: &'a str,
        original_path: Option<&'a str>,
    ) -> Result<Vec<&'a str>> {
        self.check_path(path)?;
        let mut paths = vec![path];
        if let Some(original) = original_path {
            self.check_path(original)?;
            paths.push(original);
        }
        Ok(paths)
    }

    /// The filter set on any of `paths`, such as LFS. `-filter` and no attribute both mean none.
    pub(super) fn filter_on(&self, paths: &[&str]) -> Result<Option<String>> {
        let output = self.run(&with_paths(&["check-attr", "-z", "filter"], paths))?;
        let text = String::from_utf8_lossy(&output);
        let fields: Vec<&str> = text.split('\0').collect();
        Ok(fields
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[_, _, value]| *value)
            .find(|value| !matches!(*value, "unspecified" | "unset"))
            .map(String::from))
    }

    /// The index's copy, read like `blob_side`.
    pub(super) fn index_side(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.blob_side("", path)
    }

    /// `None` when it's over the limit. Filtered like a checkout, so `autocrlf` matches the disk.
    /// An empty `base` reads the index.
    fn blob_side(&self, base: &str, path: &str) -> Result<Option<Vec<u8>>> {
        let spec = format!("{base}:{path}");
        let blob = capped(
            Self::command(&self.root, &["cat-file", "--filters", &spec]),
            SIDE_LIMIT,
        )?;
        if blob.truncated {
            return Ok(None);
        }
        if !blob.status.success() {
            return Err(blob.failure());
        }
        Ok(Some(blob.stdout))
    }

    fn disk_side(&self, path: &str) -> Result<DiskSide> {
        let file = self.root.join(path);
        let is_file = match std::fs::symlink_metadata(&file) {
            Ok(metadata) => metadata.is_file(),
            // Removed since Git listed it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        if !is_file {
            return Ok(DiskSide::NotAFile);
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&file)?
            .take(SIDE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)?;
        Ok(DiskSide::Read((bytes.len() <= SIDE_LIMIT).then_some(bytes)))
    }

    pub(super) fn head_or_empty_tree(&self) -> Result<String> {
        let head = Self::output(
            &self.root,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        )?;
        let bytes = if head.status.success() {
            head.stdout
        } else {
            self.run(&["hash-object", "-t", "tree", "--stdin"])?
        };
        Ok(String::from_utf8_lossy(&bytes).trim().into())
    }

    pub(super) fn is_untracked(&self, path: &str) -> Result<bool> {
        let listed = self.run(&with_paths(
            &["ls-files", "-z", "--others", "--exclude-standard"],
            &[path],
        ))?;
        Ok(listed.split(|b| *b == 0).any(|p| p == path.as_bytes()))
    }

    /// Exit code 1 means "found differences" here, so this can't go through `Git::checked`.
    fn untracked_patch(&self, path: &str) -> Result<FilePatch> {
        // Git lists a nested repository as `name/`, and --no-index can't show it.
        if path.ends_with('/') {
            return Ok(FilePatch {
                patch: String::new(),
                truncated: false,
            });
        }
        let args = [
            "-c",
            "core.quotepath=off",
            "diff",
            "--no-index",
            "--no-ext-diff",
            "--no-color",
            "--",
            "/dev/null",
            path,
        ];
        let diff = capped(Self::command(&self.root, &args), PATCH_LIMIT)?;
        // An unreadable file also exits 1, with only an error to show for it.
        let failed = !matches!(diff.status.code(), Some(0 | 1))
            || (diff.stdout.is_empty() && !diff.stderr.is_empty());
        if !diff.truncated && failed {
            return Err(diff.failure());
        }
        Ok(diff.into_patch())
    }

    /// Paths come from the frontend. A symlink as the last part is fine: Git shows the link's
    /// target as text, without following it. A folder on the way must not lead out of the repo.
    pub(super) fn check_path(&self, path: &str) -> Result<()> {
        let refused = || GitError::Refused(format!("Not a file in this repository: {path}"));
        let relative = Path::new(path);
        let plain = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !plain || path.is_empty() || path.contains('\0') {
            return Err(refused());
        }
        let root = self.root.canonicalize()?;
        let parent = relative
            .ancestors()
            .skip(1)
            .map(|folder| root.join(folder))
            .find(|folder| folder.exists());
        match parent.map(|folder| folder.canonicalize()) {
            Some(Ok(folder)) if folder.starts_with(&root) => Ok(()),
            Some(Err(e)) => Err(e.into()),
            _ => Err(refused()),
        }
    }
}

/// Every pathspec command goes through here. Without `--literal-pathspecs`, a file named `a*b.txt`
/// also matches `aXb.txt`.
pub(super) fn with_paths<'a>(args: &[&'a str], paths: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec!["--literal-pathspecs"];
    all.extend_from_slice(args);
    all.push("--");
    all.extend_from_slice(paths);
    all
}

struct Capped {
    stdout: Vec<u8>,
    /// The output went past the limit and the process was killed. `stdout` ends on a line boundary.
    truncated: bool,
    status: ExitStatus,
    stderr: Vec<u8>,
}

impl Capped {
    fn failure(&self) -> GitError {
        GitError::Failed(String::from_utf8_lossy(&self.stderr).trim().into())
    }

    fn into_patch(self) -> FilePatch {
        FilePatch {
            patch: String::from_utf8_lossy(&self.stdout).into_owned(),
            truncated: self.truncated,
        }
    }
}

/// `Command::output` buffers everything first; this stops reading and kills the process at `limit`.
fn capped(mut command: Command, limit: usize) -> std::io::Result<Capped> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(std::io::Error::other("Git's output pipes are missing"));
    };
    // Drained to the end, or a child that writes a lot of errors blocks and stdout never finishes.
    let errors = std::thread::spawn(move || {
        let mut kept = Vec::new();
        let _ = stderr.by_ref().take(STDERR_LIMIT).read_to_end(&mut kept);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        kept
    });
    let mut data = Vec::new();
    let read = stdout
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut data);
    let truncated = data.len() > limit;
    if truncated || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if truncated {
        data.truncate(limit);
        let end = data.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        data.truncate(end);
    }
    // After a kill, a process the child started could keep stderr open, so don't wait for it.
    let stderr = if truncated {
        Vec::new()
    } else {
        errors.join().unwrap_or_default()
    };
    Ok(Capped {
        stdout: data,
        truncated,
        status,
        stderr,
    })
}

/// The path, and the original path of a rename or copy, that follow a change's status letter.
fn change_paths<'a>(
    letter: &str,
    records: &mut impl Iterator<Item = &'a str>,
    format: &'static str,
) -> Result<(&'a str, Option<String>)> {
    let mut path = || {
        records
            .next()
            .filter(|path| !path.is_empty())
            .ok_or(GitError::Parse(format))
    };
    if matches!(letter, "R" | "C") {
        let original = path()?;
        Ok((path()?, Some(original.into())))
    } else {
        Ok((path()?, None))
    }
}

pub(super) const ABSENT: &str = "000000";
const REGULAR: &str = "100644";

/// Not a symlink (`120000`) or a submodule (`160000`).
pub(super) fn is_file_mode(mode: &str) -> bool {
    matches!(mode, ABSENT | REGULAR | "100755")
}

#[derive(Debug, PartialEq, Eq)]
struct RawChange {
    /// The status letter, without a rename's score.
    status: String,
    old_mode: String,
    new_mode: String,
    path: String,
    original_path: Option<String>,
}

/// `diff --raw -z`: `:<old mode> <new mode> <old id> <new id> <status>`, then the paths.
fn parse_raw(bytes: &[u8]) -> Result<Vec<RawChange>> {
    let text = std::str::from_utf8(bytes).map_err(|_| GitError::Parse("raw (non-UTF-8 path)"))?;
    let mut records = text.split('\0');
    let mut result = Vec::new();
    while let Some(record) = records.next().filter(|record| !record.is_empty()) {
        let fields: Vec<&str> = record
            .strip_prefix(':')
            .ok_or(GitError::Parse("raw"))?
            .split(' ')
            .collect();
        let [old_mode, new_mode, _, _, code] = fields[..] else {
            return Err(GitError::Parse("raw"));
        };
        let letter = code.get(..1).ok_or(GitError::Parse("raw"))?;
        let (path, original_path) = change_paths(letter, &mut records, "raw")?;
        result.push(RawChange {
            status: letter.into(),
            old_mode: old_mode.into(),
            new_mode: new_mode.into(),
            path: path.into(),
            original_path,
        });
    }
    Ok(result)
}

enum DiskSide {
    /// `None` when it's over the limit.
    Read(Option<Vec<u8>>),
    NotAFile,
}

fn side_text(bytes: Vec<u8>) -> std::result::Result<String, &'static str> {
    if bytes.contains(&0) {
        return Err("This is a binary file.");
    }
    String::from_utf8(bytes).map_err(|_| "This file isn't UTF-8.")
}

fn normalized_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn has_lone_cr(text: &str) -> bool {
    text.replace("\r\n", "").contains('\r')
}

/// With no context, only hunk headers start with `@@`: every other line of a hunk starts with
/// `+`, `-` or `\\`, and file headers with a word.
fn parse_hunks(bytes: &[u8]) -> Result<Vec<Hunk>> {
    let invalid = || GitError::Parse("hunk");
    let range = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, lines)) => Some((start.parse().ok()?, lines.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let mut hunks = Vec::new();
    for line in bytes.split(|b| *b == b'\n') {
        let Some(rest) = line.strip_prefix(b"@@ -") else {
            continue;
        };
        let end = rest
            .windows(3)
            .position(|bytes| bytes == b" @@")
            .ok_or_else(invalid)?;
        let ranges = std::str::from_utf8(&rest[..end]).map_err(|_| invalid())?;
        let (base, current) = ranges.split_once(" +").ok_or_else(invalid)?;
        let (base_start, base_lines) = range(base).ok_or_else(invalid)?;
        let (current_start, current_lines) = range(current).ok_or_else(invalid)?;
        hunks.push(Hunk {
            base_start,
            base_lines,
            current_start,
            current_lines,
        });
    }
    Ok(hunks)
}

/// Added and deleted line counts by path; `None` for a binary file. A rename's record has an
/// empty path, followed by the old and new paths as separate NUL records.
fn parse_numstat(bytes: &[u8]) -> Result<HashMap<String, Option<(u64, u64)>>> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| GitError::Parse("numstat (non-UTF-8 path)"))?;
    let mut records = text.split('\0');
    let mut result = HashMap::new();
    while let Some(record) = records.next().filter(|record| !record.is_empty()) {
        let mut fields = record.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(GitError::Parse("numstat"));
        };
        let path = if path.is_empty() {
            records.next().ok_or(GitError::Parse("numstat"))?;
            records
                .next()
                .filter(|path| !path.is_empty())
                .ok_or(GitError::Parse("numstat"))?
        } else {
            path
        };
        let counts = match (added, deleted) {
            ("-", "-") => None,
            _ => Some((
                added.parse().map_err(|_| GitError::Parse("numstat"))?,
                deleted.parse().map_err(|_| GitError::Parse("numstat"))?,
            )),
        };
        result.insert(path.to_string(), counts);
    }
    Ok(result)
}

/// A file's staged and unstaged entries, from `git status` records, which give each side's status
/// letter, renames in the index, untracked files and conflicts. Counts come from each side's
/// `--numstat`. Each list is sorted by path.
fn split_changes(
    status: &[ChangedFile],
    staged_counts: &HashMap<String, Option<(u64, u64)>>,
    unstaged_counts: &HashMap<String, Option<(u64, u64)>>,
) -> (Vec<FileChange>, Vec<FileChange>) {
    let entry = |letter: char, file: &ChangedFile, counts: &HashMap<String, Option<(u64, u64)>>| {
        let counted = counts.get(&file.path).copied();
        FileChange {
            status: letter.to_string(),
            path: file.path.clone(),
            original_path: file
                .original_path
                .clone()
                .filter(|_| matches!(letter, 'R' | 'C')),
            added: counted.flatten().map(|(added, _)| added),
            deleted: counted.flatten().map(|(_, deleted)| deleted),
            binary: matches!(counted, Some(None)),
        }
    };
    let (mut staged, mut unstaged) = (Vec::new(), Vec::new());
    for file in status {
        if file.status == "?" {
            unstaged.push(FileChange {
                status: "?".into(),
                path: file.path.clone(),
                original_path: None,
                added: None,
                deleted: None,
                binary: false,
            });
            continue;
        }
        if is_conflict(&file.status) {
            unstaged.push(entry('U', file, unstaged_counts));
            continue;
        }
        let mut sides = file.status.chars();
        let (Some(index), Some(tree)) = (sides.next(), sides.next()) else {
            continue;
        };
        if index != '.' {
            staged.push(entry(index, file, staged_counts));
        }
        if tree != '.' {
            unstaged.push(entry(tree, file, unstaged_counts));
        }
    }
    staged.sort_by(|a, b| a.path.cmp(&b.path));
    unstaged.sort_by(|a, b| a.path.cmp(&b.path));
    (staged, unstaged)
}

/// FNV-1a, 64 bits, as hex. It only tells whether a file changed since it was read; it isn't a
/// defence against anyone choosing contents.
pub fn content_hash(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub(super) fn is_conflict(xy: &str) -> bool {
    xy.contains('U') || xy == "AA" || xy == "DD"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::parse_status;

    fn fixture(text: &str) -> Vec<u8> {
        text.replace("\\0\n", "\0").into_bytes()
    }

    #[test]
    fn captured_git_243_numstat_fixture() {
        let counts = parse_numstat(&fixture(include_str!("fixtures/numstat.txt"))).unwrap();
        assert_eq!(counts.len(), 9);
        assert_eq!(counts["bin.dat"], None);
        assert_eq!(counts["new name.txt"], Some((0, 0)));
        assert!(!counts.contains_key("old.txt"));
        assert_eq!(counts["tab\there.txt"], Some((2, 1)));
        assert_eq!(counts["new\nline.txt"], Some((1, 1)));
        assert_eq!(counts["with space.txt"], Some((0, 1)));
    }

    #[test]
    fn captured_git_243_raw_fixture() {
        let parsed = parse_raw(&fixture(include_str!("fixtures/raw.txt"))).unwrap();
        let file = |path: &str| parsed.iter().find(|f| f.path == path).unwrap();
        assert_eq!(file("edit.txt").old_mode, "100644");
        assert_eq!(file("edit.txt").new_mode, "100644");
        assert_eq!(file("gone.txt").new_mode, ABSENT);
        assert_eq!(file("added.txt").old_mode, ABSENT);
        assert_eq!(file("run.sh").new_mode, "100755");
        assert_eq!(file("link").new_mode, "120000");
        assert_eq!(file("sub").old_mode, "160000");
        assert_eq!(
            file("new name.txt").original_path.as_deref(),
            Some("old.txt")
        );
        for path in [
            "a*b.txt",
            ":(top)x.txt",
            "tab\there.txt",
            "new\nline.txt",
            "ünï.txt",
        ] {
            assert_eq!(file(path).path, path);
        }
        assert!(!is_file_mode(&file("link").new_mode));
        assert!(!is_file_mode(&file("sub").new_mode));
        assert!(is_file_mode(&file("run.sh").new_mode));
        assert!(is_file_mode(&file("gone.txt").new_mode));
    }

    #[test]
    fn captured_git_243_hunks_fixture() {
        let hunk = |base_start, base_lines, current_start, current_lines| Hunk {
            base_start,
            base_lines,
            current_start,
            current_lines,
        };
        // Includes a function name after the range, and an added line that looks like a header.
        assert_eq!(
            parse_hunks(include_bytes!("fixtures/hunks.txt")).unwrap(),
            [
                hunk(0, 0, 1, 1),
                hunk(2, 1, 3, 1),
                hunk(4, 2, 4, 0),
                hunk(8, 1, 7, 2),
                hunk(10, 0, 11, 1),
            ]
        );
    }

    #[test]
    fn invalid_hunk_headers_are_errors() {
        for header in [
            "@@ -1 +1",
            "@@ -1 @@",
            "@@ -x +1 @@",
            "@@ -1,y +1 @@",
            "@@ -1 +\u{e9} @@",
        ] {
            assert!(parse_hunks(header.as_bytes()).is_err(), "{header}");
        }
        assert_eq!(parse_hunks(b"+@@ -1 +1 @@\n-@@ -1 +1 @@\n").unwrap(), []);
    }

    #[test]
    fn a_lone_cr_is_found_and_crlf_is_not() {
        assert!(has_lone_cr("a\rb\n"));
        assert!(has_lone_cr("a\r\r\nb"));
        assert!(!has_lone_cr("a\r\nb\r\n"));
        assert!(!has_lone_cr("a\nb"));
    }

    #[test]
    fn invalid_lists_are_errors() {
        assert!(parse_numstat(b"1\t1\0").is_err());
        assert!(parse_numstat(b"x\t1\tpath\0").is_err());
        assert!(parse_numstat(b"0\t0\t\0old\0").is_err());
        assert!(parse_numstat(b"1\t1\t\xff\0").is_err());
        assert!(parse_raw(b"100644 100644 a b M\0path\0").is_err());
        assert!(parse_raw(b":100644 100644 a b\0path\0").is_err());
        assert!(parse_raw(b":100644 100644 a b M\0").is_err());
        assert!(parse_raw(b":100644 100644 a b R100\0old\0").is_err());
        assert!(parse_raw(b":100644 100644 a b M\0\xff\0").is_err());
    }

    #[test]
    fn splits_staged_and_unstaged_work_with_their_own_counts() {
        let status = parse_status(
            b"1 MM N... 100644 100644 100644 a b both\0u UU N... 100644 100644 100644 100644 a b c conflict\x001 D. N... 100644 000000 000000 a b rm-cached\x002 RM N... 100644 100644 100644 a b R100 new\0old\x001 M. N... 100644 100644 100644 a b staged\x001 .M N... 100644 100644 100644 a b unstaged\x001 .M N... 100644 100644 100644 a b bin\0? rm-cached\0? a-new-file\0",
        )
        .unwrap();
        let staged_counts =
            parse_numstat(b"1\t2\tboth\x000\t1\trm-cached\x000\t0\t\0old\0new\x001\t1\tstaged\0")
                .unwrap();
        let unstaged_counts = parse_numstat(
            b"3\t4\tboth\x002\t0\tnew\x005\t0\tconflict\x001\t1\tunstaged\0-\t-\tbin\0",
        )
        .unwrap();
        let (staged, unstaged) = split_changes(&status.files, &staged_counts, &unstaged_counts);
        let paths = |files: &[FileChange]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        let find = |files: &[FileChange], path: &str| {
            files.iter().find(|f| f.path == path).unwrap().clone()
        };
        assert_eq!(paths(&staged), ["both", "new", "rm-cached", "staged"]);
        assert_eq!(
            paths(&unstaged),
            [
                "a-new-file",
                "bin",
                "both",
                "conflict",
                "new",
                "rm-cached",
                "unstaged"
            ]
        );
        let both = (find(&staged, "both"), find(&unstaged, "both"));
        assert_eq!((both.0.added, both.0.deleted), (Some(1), Some(2)));
        assert_eq!((both.1.added, both.1.deleted), (Some(3), Some(4)));
        let renamed = find(&staged, "new");
        assert_eq!(renamed.status, "R");
        assert_eq!(renamed.original_path.as_deref(), Some("old"));
        // The rename is the index's; on disk the new name was only modified.
        let edited = find(&unstaged, "new");
        assert_eq!((edited.status.as_str(), edited.original_path), ("M", None));
        assert_eq!(find(&unstaged, "conflict").status, "U");
        assert!(!staged.iter().any(|f| f.path == "conflict"));
        assert_eq!(find(&staged, "rm-cached").status, "D");
        assert_eq!(find(&unstaged, "rm-cached").status, "?");
        assert!(find(&unstaged, "bin").binary && find(&unstaged, "bin").added.is_none());
        let untracked = find(&unstaged, "a-new-file");
        assert_eq!(untracked.status, "?");
        assert!(!untracked.binary && untracked.added.is_none());
    }

    #[test]
    fn content_hash_is_fnv_1a_64() {
        assert_eq!(content_hash(b""), "cbf29ce484222325");
        assert_eq!(content_hash(b"a"), "af63dc4c8601ec8c");
        assert_eq!(content_hash(b"foobar"), "85944171f73967e8");
    }

    #[cfg(unix)]
    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[cfg(unix)]
    #[test]
    fn capped_output_stops_on_a_line_boundary_and_kills_the_process() {
        let file = std::env::temp_dir().join(format!("ao-capped-{}", uuid::Uuid::new_v4()));
        let script = format!("echo $$ > '{}'; exec yes line", file.display());
        let output = capped(sh(&script), 1000).unwrap();
        assert!(output.truncated);
        assert_eq!(output.stdout.len(), 1000 / 5 * 5);
        assert!(output.stdout.ends_with(b"line\n"));
        let pid = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        #[cfg(target_os = "linux")]
        assert!(!Path::new("/proc").join(pid.trim()).exists());
    }

    #[cfg(unix)]
    #[test]
    fn capped_output_at_the_limit_is_complete() {
        let output = capped(sh("printf 1234"), 4).unwrap();
        assert!(!output.truncated && output.status.success());
        assert_eq!(output.stdout, b"1234");
        // One long line: nothing can be kept without cutting it.
        let output = capped(sh("printf 12345"), 4).unwrap();
        assert!(output.truncated);
        assert_eq!(output.stdout, b"");
    }

    #[cfg(unix)]
    #[test]
    fn capped_output_drains_stderr_and_keeps_its_start() {
        // Far more than a pipe buffer: without draining, the child would block before `echo`.
        let script =
            "printf 'first error\\n' >&2; head -c 2000000 /dev/zero >&2; echo done; exit 3";
        let output = capped(sh(script), 1000).unwrap();
        assert!(!output.truncated);
        assert_eq!(output.stdout, b"done\n");
        assert_eq!(output.status.code(), Some(3));
        assert!(output.stderr.starts_with(b"first error"));
        assert_eq!(output.stderr.len() as u64, STDERR_LIMIT);
    }
}
