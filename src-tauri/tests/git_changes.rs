//! Reading a workspace's changes from real repositories, through the session manager like the app
//! does. Setup uses the same argument-array process boundary as production.
use spindle_lib::agents::hierarchy::{NewRepo, NewWorkspace};
use spindle_lib::agents::worktrees::NewWorktree;
use spindle_lib::agents::{SessionEvents, SessionManager, providers::ProviderRegistry};
use spindle_lib::domain::{SessionInfo, Workspace, WorkspaceKind};
use spindle_lib::git::Git;
use spindle_lib::git::changes::{
    FileChange, FileSides, Hunk, Side, WorkspaceChanges, content_hash,
};
use spindle_lib::storage::Store;
use std::path::{Path, PathBuf};

struct NoEvents;
impl SessionEvents for NoEvents {
    fn sessions_changed(&self, _: Vec<SessionInfo>) {}
}

struct Env {
    dir: PathBuf,
    root: PathBuf,
    manager: SessionManager,
    project: String,
    workspace: String,
}

impl Env {
    /// A repository with one commit on `main`, its root as the workspace.
    fn new() -> Self {
        let env = Self::uncommitted();
        std::fs::write(env.root.join("tracked file.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(env.root.join("gone.txt"), "gone\n").unwrap();
        std::fs::write(env.root.join("old name.txt"), "moved\nlines\nhere\n").unwrap();
        std::fs::write(env.root.join("binary.dat"), b"\0\x01\x02").unwrap();
        run(&env.root, &["add", "."]);
        run(&env.root, &["commit", "-m", "initial"]);
        env
    }

    /// A repository with no commits yet.
    fn uncommitted() -> Self {
        let dir = std::env::temp_dir().join(format!("ao git changes {}", uuid::Uuid::new_v4()));
        let root = dir.join("my repo");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "--initial-branch=main"]);
        run(&root, &["config", "user.name", "Test"]);
        run(&root, &["config", "user.email", "test@example.invalid"]);
        run(&root, &["config", "commit.gpgsign", "false"]);
        run(&root, &["config", "core.autocrlf", "false"]);
        let manager = SessionManager::new(
            ProviderRegistry::builtin(),
            Store::open(&dir.join("state.sqlite3")).unwrap(),
            Box::new(NoEvents),
        );
        let project = manager
            .create_repo(NewRepo {
                name: "Repo".into(),
                root_path: root.to_string_lossy().into(),
                add_root_workspace: true,
                project_id: None,
            })
            .unwrap()
            .id;
        let workspace = manager.tree().unwrap().workspaces[0].id.clone();
        Self {
            dir,
            root,
            manager,
            project,
            workspace,
        }
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        run(&self.root, args)
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "."]);
        self.git(&["commit", "-m", message]);
    }

    fn changes(&self) -> WorkspaceChanges {
        self.manager
            .workspace_changes(&self.workspace)
            .unwrap()
            .unwrap()
    }

    /// The side the file is listed on, unstaged first: most tests have it on one only.
    fn side(&self, path: &str) -> Side {
        side_of(&self.changes(), path)
    }

    fn patch(&self, path: &str, original: Option<&str>) -> String {
        let side = self.side(path);
        let patch = self
            .manager
            .file_patch(&self.workspace, path, original, side)
            .unwrap();
        assert!(!patch.truncated);
        patch.patch
    }

    fn refused(&self, path: &str) -> String {
        self.manager
            .file_patch(&self.workspace, path, None, Side::Unstaged)
            .unwrap_err()
            .to_string()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn run(path: &Path, args: &[&str]) -> String {
    String::from_utf8(Git::run_at(path, args).unwrap()).unwrap()
}

fn all(changes: &WorkspaceChanges) -> impl Iterator<Item = &FileChange> {
    changes.unstaged.iter().chain(&changes.staged)
}

/// Unstaged first, like `Env::side`.
fn find<'a>(changes: &'a WorkspaceChanges, path: &str) -> &'a FileChange {
    all(changes)
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} is not in {changes:?}"))
}

fn side_of(changes: &WorkspaceChanges, path: &str) -> Side {
    if changes.unstaged.iter().any(|f| f.path == path) {
        Side::Unstaged
    } else {
        Side::Staged
    }
}

/// Every path on either side, once.
fn paths(changes: &WorkspaceChanges) -> Vec<&str> {
    let mut paths: Vec<&str> = all(changes).map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

fn listed(changes: &WorkspaceChanges, side: Side) -> Vec<&str> {
    let files = match side {
        Side::Staged => &changes.staged,
        Side::Unstaged => &changes.unstaged,
    };
    files.iter().map(|f| f.path.as_str()).collect()
}

/// Edits, a delete, a rename, a binary change and an untracked file.
fn make_changes(env: &Env) {
    env.write("tracked file.txt", "one\nTWO\nthree\nfour\n");
    std::fs::remove_file(env.root.join("gone.txt")).unwrap();
    env.git(&["mv", "old name.txt", "new name.txt"]);
    std::fs::write(env.root.join("binary.dat"), b"\0\x03\x04").unwrap();
    env.write("untracked.txt", "fresh\n");
}

#[test]
fn lists_every_kind_of_change() {
    let env = Env::new();
    make_changes(&env);
    let changes = env.changes();
    assert_eq!(changes.branch.as_deref(), Some("main"));
    assert_eq!((changes.total_staged, changes.total_unstaged), (1, 4));
    assert_eq!(listed(&changes, Side::Staged), ["new name.txt"]);
    assert_eq!(
        paths(&changes),
        [
            "binary.dat",
            "gone.txt",
            "new name.txt",
            "tracked file.txt",
            "untracked.txt"
        ]
    );

    let edit = find(&changes, "tracked file.txt");
    assert_eq!(edit.status, "M");
    assert_eq!((edit.added, edit.deleted), (Some(2), Some(1)));
    assert!(!changes.staged.iter().any(|f| f.path == "tracked file.txt"));
    assert_eq!(find(&changes, "gone.txt").status, "D");
    let rename = find(&changes, "new name.txt");
    assert_eq!(rename.status, "R");
    assert_eq!(rename.original_path.as_deref(), Some("old name.txt"));
    assert_eq!(side_of(&changes, "new name.txt"), Side::Staged);
    let binary = find(&changes, "binary.dat");
    assert!(binary.binary && binary.added.is_none());
    let untracked = find(&changes, "untracked.txt");
    assert_eq!(untracked.status, "?");
    assert!(!untracked.binary && untracked.added.is_none());

    let patch = env.patch("tracked file.txt", None);
    assert!(patch.contains("-two\n+TWO\n"), "{patch}");
    let patch = env.patch("gone.txt", None);
    assert!(patch.contains("deleted file mode"), "{patch}");
    let patch = env.patch("binary.dat", None);
    assert!(patch.contains("Binary files"), "{patch}");
    let patch = env.patch("untracked.txt", None);
    assert!(
        patch.contains("new file mode") && patch.contains("+fresh\n"),
        "{patch}"
    );
}

#[test]
fn renames_need_both_paths() {
    let env = Env::new();
    env.git(&["mv", "old name.txt", "new name.txt"]);
    let both = env.patch("new name.txt", Some("old name.txt"));
    assert!(both.contains("rename from old name.txt"), "{both}");
    let alone = env.patch("new name.txt", None);
    assert!(alone.contains("new file mode"), "{alone}");
}

fn linked_worktree(env: &Env, branch: &str) -> Workspace {
    env.manager
        .create_worktree(NewWorktree {
            repo_id: env.project.clone(),
            feature_id: None,
            name: None,
            branch: branch.into(),
            new_branch: true,
            base_branch: None,
            path: None,
        })
        .unwrap()
}

#[test]
fn a_linked_worktree_lists_only_its_uncommitted_work() {
    let env = Env::new();
    let worktree = linked_worktree(&env, "feature/slash");
    let path = PathBuf::from(&worktree.path);
    std::fs::write(path.join("committed.txt"), "committed\n").unwrap();
    run(&path, &["add", "."]);
    run(&path, &["commit", "-m", "work"]);
    std::fs::write(path.join("uncommitted.txt"), "wip\n").unwrap();
    let changes = env
        .manager
        .workspace_changes(&worktree.id)
        .unwrap()
        .unwrap();
    assert_eq!(paths(&changes), ["uncommitted.txt"]);
    assert_eq!(changes.branch.as_deref(), Some("feature/slash"));
}

#[test]
fn detached_head_lists_uncommitted_work() {
    let env = Env::new();
    env.git(&["switch", "--detach"]);
    env.write("wip.txt", "wip\n");
    let changes = env.changes();
    assert_eq!(changes.branch, None);
    assert_eq!(paths(&changes), ["wip.txt"]);
}

#[test]
fn no_commits_yet_compares_against_the_empty_tree() {
    let env = Env::uncommitted();
    env.write("first.txt", "first\n");
    env.write("staged.txt", "staged\n");
    env.git(&["add", "staged.txt"]);
    let changes = env.changes();
    assert_eq!(changes.head, None);
    assert_eq!(paths(&changes), ["first.txt", "staged.txt"]);
    assert_eq!(find(&changes, "staged.txt").status, "A");
    assert_eq!(listed(&changes, Side::Staged), ["staged.txt"]);
    let patch = env.patch("staged.txt", None);
    assert!(patch.contains("+staged\n"), "{patch}");
    let patch = env.patch("first.txt", None);
    assert!(patch.contains("+first\n"), "{patch}");
}

#[test]
fn subfolder_workspace_lists_the_whole_repo_with_root_relative_paths() {
    let env = Env::new();
    env.write("sub/inside.txt", "in\n");
    env.write("outside.txt", "out\n");
    env.commit("more");
    env.write("sub/inside.txt", "changed\n");
    env.write("outside.txt", "changed\n");
    env.write("sub/new.txt", "new\n");
    let workspace = env
        .manager
        .create_workspace(NewWorkspace {
            repo_id: env.project.clone(),
            feature_id: None,
            name: Some("Sub".into()),
            kind: WorkspaceKind::Plain,
            path: Some(env.root.join("sub").to_string_lossy().into()),
        })
        .unwrap();
    let changes = env
        .manager
        .workspace_changes(&workspace.id)
        .unwrap()
        .unwrap();
    assert_eq!(
        paths(&changes),
        ["outside.txt", "sub/inside.txt", "sub/new.txt"]
    );
    for path in paths(&changes) {
        let side = side_of(&changes, path);
        let patch = env
            .manager
            .file_patch(&workspace.id, path, None, side)
            .unwrap();
        assert!(patch.patch.contains(path), "{path}: {}", patch.patch);
    }
    assert_eq!(
        std::fs::canonicalize(&changes.repo_root).unwrap(),
        std::fs::canonicalize(&env.root).unwrap()
    );
}

#[test]
fn not_a_repository_is_none_and_a_missing_folder_is_an_error() {
    let env = Env::new();
    let plain = env.dir.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let workspace = env
        .manager
        .create_workspace(NewWorkspace {
            repo_id: env.project.clone(),
            feature_id: None,
            name: Some("Plain".into()),
            kind: WorkspaceKind::Plain,
            path: Some(plain.to_string_lossy().into()),
        })
        .unwrap();
    let changes = env.manager.workspace_changes(&workspace.id);
    assert_eq!(changes.unwrap(), None);
    assert!(
        env.manager
            .file_patch(&workspace.id, "a.txt", None, Side::Unstaged)
            .is_err()
    );
    std::fs::remove_dir_all(&plain).unwrap();
    assert!(env.manager.workspace_changes(&workspace.id).is_err());
}

#[test]
fn autocrlf_does_not_make_whole_file_diffs() {
    let env = Env::new();
    env.git(&["config", "core.autocrlf", "true"]);
    env.write("tracked file.txt", "one\r\nTWO\r\nthree\r\n");
    let changes = env.changes();
    let edit = find(&changes, "tracked file.txt");
    assert_eq!((edit.added, edit.deleted), (Some(1), Some(1)));
}

#[test]
fn diff_and_color_config_are_ignored() {
    let env = Env::new();
    env.git(&["config", "diff.external", "this-program-does-not-exist"]);
    env.git(&["config", "color.ui", "always"]);
    env.write("tracked file.txt", "changed\n");
    env.write("untracked.txt", "fresh\n");
    assert_eq!(env.changes().total_unstaged, 2);
    for path in ["tracked file.txt", "untracked.txt"] {
        let patch = env.patch(path, None);
        assert!(patch.starts_with("diff --git "), "{patch}");
        assert!(!patch.contains('\u{1b}'), "{patch}");
    }
}

#[test]
fn pathspecs_are_literal() {
    let env = Env::new();
    if cfg!(windows) {
        return; // `*` and `:` aren't valid in Windows file names.
    }
    env.write("a*b.txt", "literal\n");
    env.write("aXb.txt", "other\n");
    env.write(":(top)x.txt", "top\n");
    env.commit("names");
    env.write("a*b.txt", "literal changed\n");
    env.write("aXb.txt", "other changed\n");
    env.write(":(top)x.txt", "top changed\n");
    let patch = env.patch("a*b.txt", None);
    assert!(patch.contains("+literal changed\n"), "{patch}");
    assert!(!patch.contains("other changed"), "{patch}");
    let patch = env.patch(":(top)x.txt", None);
    assert!(patch.contains("+top changed\n"), "{patch}");
    assert!(!patch.contains("literal changed"), "{patch}");
}

#[cfg(unix)]
#[test]
fn unusual_file_names_round_trip() {
    let env = Env::new();
    for name in [
        "with space.txt",
        "tab\there.txt",
        "new\nline.txt",
        "ünï.txt",
        "-dash.txt",
    ] {
        env.write(name, "x\n");
    }
    let changes = env.changes();
    assert_eq!(changes.total_unstaged, 5);
    for file in &changes.unstaged {
        let patch = env.patch(&file.path, None);
        assert!(patch.contains("+x\n"), "{:?}: {patch}", file.path);
    }
    // Readable in the patch header, not octal-escaped.
    let patch = env.patch("ünï.txt", None);
    assert!(patch.contains("b/ünï.txt"), "{patch}");
}

#[test]
fn conflicts_are_marked() {
    let env = Env::new();
    env.git(&["switch", "-c", "side"]);
    env.write("tracked file.txt", "side\n");
    env.commit("side");
    env.git(&["switch", "main"]);
    env.write("tracked file.txt", "main\n");
    env.commit("main");
    assert!(Git::run_at(&env.root, &["merge", "side"]).is_err());
    let changes = env.changes();
    let conflict = find(&changes, "tracked file.txt");
    assert_eq!(conflict.status, "U");
    assert!(changes.staged.is_empty());
    assert!(changes.conflicts);
}

#[test]
fn a_path_both_deleted_and_untracked_is_listed_on_each_side() {
    let env = Env::new();
    env.git(&["rm", "--cached", "tracked file.txt"]);
    let changes = env.changes();
    assert_eq!(listed(&changes, Side::Staged), ["tracked file.txt"]);
    assert_eq!(listed(&changes, Side::Unstaged), ["tracked file.txt"]);
    assert_eq!(changes.staged[0].status, "D");
    assert_eq!(changes.unstaged[0].status, "?");
    let patch = env
        .manager
        .file_patch(&env.workspace, "tracked file.txt", None, Side::Staged)
        .unwrap()
        .patch;
    assert!(patch.contains("deleted file mode"), "{patch}");
    let patch = env.patch("tracked file.txt", None);
    assert!(patch.contains("new file mode"), "{patch}");
}

#[test]
fn a_nested_repository_has_an_empty_patch() {
    let env = Env::new();
    let nested = env.root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    run(&nested, &["init", "--initial-branch=main"]);
    run(&nested, &["config", "user.name", "Test"]);
    run(&nested, &["config", "user.email", "test@example.invalid"]);
    std::fs::write(nested.join("z.txt"), "z\n").unwrap();
    run(&nested, &["add", "."]);
    run(&nested, &["commit", "-m", "nested"]);
    let changes = env.changes();
    assert_eq!(paths(&changes), ["nested/"]);
    assert_eq!(env.patch("nested/", None), "");
}

#[test]
fn only_files_git_reports_can_be_read() {
    let env = Env::new();
    env.write(".gitignore", "ignored.txt\n");
    env.write("ignored.txt", "secret\n");
    // Neither ignored files nor Git's own files come back through the untracked path.
    assert_eq!(env.patch("ignored.txt", None), "");
    assert_eq!(env.patch(".git/config", None), "");
    assert_eq!(env.patch("does-not-exist.txt", None), "");
}

#[test]
fn paths_are_validated() {
    let env = Env::new();
    let absolute = env.root.join("tracked file.txt");
    for path in [
        absolute.to_str().unwrap(),
        "../outside.txt",
        "sub/../../outside.txt",
        "sub/../tracked file.txt",
        "",
        "nul\0byte",
    ] {
        let message = env.refused(path);
        assert!(
            message.contains("Not a file in this repository"),
            "{path}: {message}"
        );
    }
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let env = Env::new();
    let outside = env.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "secret\n").unwrap();
    std::os::unix::fs::symlink(&outside, env.root.join("folder-link")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), env.root.join("file-link")).unwrap();

    assert!(env.refused("folder-link/secret.txt").contains("Not a file"));
    assert!(
        env.manager
            .file_patch(
                &env.workspace,
                "tracked file.txt",
                Some("folder-link/secret.txt"),
                Side::Unstaged
            )
            .is_err()
    );
    // The link itself is a change Git reports: its target as text, never the file's contents.
    let patch = env.patch("file-link", None);
    assert!(patch.contains("new file mode 120000"), "{patch}");
    assert!(!patch.contains("+secret"), "{patch}");
}

#[test]
fn a_big_patch_stops_on_a_line_boundary_with_no_child_left_running() {
    let env = Env::new();
    let line = "x".repeat(99);
    env.write("big.txt", &format!("{line}\n").repeat(20_000));
    let patch = env
        .manager
        .file_patch(&env.workspace, "big.txt", None, Side::Unstaged)
        .unwrap();
    assert!(patch.truncated);
    assert!(patch.patch.len() <= 1024 * 1024);
    assert!(patch.patch.len() > 1024 * 1024 - 200);
    assert!(patch.patch.ends_with(&format!("+{line}\n")));

    env.commit("big");
    env.write("big.txt", "");
    let patch = env
        .manager
        .file_patch(&env.workspace, "big.txt", None, Side::Unstaged)
        .unwrap();
    assert!(patch.truncated);
    assert!(patch.patch.ends_with(&format!("-{line}\n")));

    #[cfg(target_os = "linux")]
    for process in std::fs::read_dir("/proc").unwrap().flatten() {
        if let Ok(cwd) = std::fs::read_link(process.path().join("cwd")) {
            assert!(
                !cwd.starts_with(&env.root),
                "{:?} is still running",
                process.path()
            );
        }
    }
}

fn sides(env: &Env, path: &str, original: Option<&str>) -> (String, String) {
    sides_on(env, env.side(path), path, original)
}

fn sides_on(env: &Env, side: Side, path: &str, original: Option<&str>) -> (String, String) {
    match env
        .manager
        .file_sides(&env.workspace, path, original, side)
        .unwrap()
    {
        FileSides::Available { base, current, .. } => (base, current),
        FileSides::Unavailable { reason } => panic!("{path}: {reason}"),
    }
}

fn texts(sides: FileSides) -> (String, String) {
    match sides {
        FileSides::Available { base, current, .. } => (base, current),
        FileSides::Unavailable { reason } => panic!("{reason}"),
    }
}

fn hunks(env: &Env, path: &str, original: Option<&str>) -> Vec<Hunk> {
    match env
        .manager
        .file_sides(&env.workspace, path, original, env.side(path))
        .unwrap()
    {
        FileSides::Available { hunks, .. } => hunks,
        FileSides::Unavailable { reason } => panic!("{path}: {reason}"),
    }
}

fn hunk(base_start: u32, base_lines: u32, current_start: u32, current_lines: u32) -> Hunk {
    Hunk {
        base_start,
        base_lines,
        current_start,
        current_lines,
    }
}

fn no_preview(env: &Env, path: &str) -> String {
    match env
        .manager
        .file_sides(&env.workspace, path, None, env.side(path))
        .unwrap()
    {
        FileSides::Unavailable { reason } => reason,
        FileSides::Available { base, current, .. } => panic!("{path}: {base:?} {current:?}"),
    }
}

#[test]
fn sides_cover_every_kind_of_change() {
    let env = Env::new();
    make_changes(&env);
    assert_eq!(
        sides(&env, "tracked file.txt", None),
        ("one\ntwo\nthree\n".into(), "one\nTWO\nthree\nfour\n".into())
    );
    assert_eq!(
        sides(&env, "gone.txt", None),
        ("gone\n".into(), String::new())
    );
    assert_eq!(
        sides(&env, "untracked.txt", None),
        (String::new(), "fresh\n".into())
    );
    env.write("new name.txt", "moved\nlines\nhere\nand edited\n");
    assert_eq!(
        sides(&env, "new name.txt", Some("old name.txt")),
        (
            "moved\nlines\nhere\n".into(),
            "moved\nlines\nhere\nand edited\n".into()
        )
    );
    // Staged, given only the new path, Git reports an addition, the same as `file_patch`.
    assert_eq!(sides_on(&env, Side::Staged, "new name.txt", None).0, "");
    assert!(no_preview(&env, "binary.dat").contains("binary"));
}

#[test]
fn staged_sides_are_head_and_the_index_and_unstaged_the_index_and_the_disk() {
    let env = Env::new();
    env.write("tracked file.txt", "staged\n");
    env.git(&["add", "."]);
    env.write("tracked file.txt", "on disk\n");
    assert_eq!(
        sides_on(&env, Side::Staged, "tracked file.txt", None),
        ("one\ntwo\nthree\n".into(), "staged\n".into())
    );
    assert_eq!(
        sides_on(&env, Side::Unstaged, "tracked file.txt", None),
        ("staged\n".into(), "on disk\n".into())
    );
    let hashes = |side| match env
        .manager
        .file_sides(&env.workspace, "tracked file.txt", None, side)
        .unwrap()
    {
        FileSides::Available {
            base_hash,
            current_hash,
            ..
        } => (base_hash, current_hash),
        FileSides::Unavailable { reason } => panic!("{reason}"),
    };
    // The index is the same copy from either side.
    assert_eq!(hashes(Side::Staged).1, hashes(Side::Unstaged).0);
    assert_eq!(hashes(Side::Unstaged).1, Some(content_hash(b"on disk\n")));
    // `git rm --cached`: deleted in the index, and untracked on disk.
    env.git(&["rm", "--cached", "gone.txt"]);
    assert_eq!(
        sides_on(&env, Side::Staged, "gone.txt", None),
        ("gone\n".into(), String::new())
    );
    assert_eq!(
        sides_on(&env, Side::Unstaged, "gone.txt", None),
        (String::new(), "gone\n".into())
    );
    let patch = env
        .manager
        .file_patch(&env.workspace, "tracked file.txt", None, Side::Staged)
        .unwrap()
        .patch;
    assert!(
        patch.contains("+staged\n") && !patch.contains("on disk"),
        "{patch}"
    );
}

#[test]
fn sides_work_with_no_commits() {
    let env = Env::uncommitted();
    env.write("staged.txt", "staged\n");
    env.git(&["add", "."]);
    assert_eq!(
        sides(&env, "staged.txt", None),
        (String::new(), "staged\n".into())
    );
}

#[test]
fn sides_use_literal_names() {
    let env = Env::new();
    if cfg!(windows) {
        return; // `*` and `:` aren't valid in Windows file names.
    }
    env.write("a*b.txt", "literal\n");
    env.write("aXb.txt", "other\n");
    env.write(":(top)x.txt", "top\n");
    env.commit("names");
    env.write("a*b.txt", "literal changed\n");
    env.write("aXb.txt", "other changed\n");
    env.write(":(top)x.txt", "top changed\n");
    assert_eq!(
        sides(&env, "a*b.txt", None),
        ("literal\n".into(), "literal changed\n".into())
    );
    assert_eq!(
        sides(&env, ":(top)x.txt", None),
        ("top\n".into(), "top changed\n".into())
    );
}

#[test]
fn sides_use_root_relative_paths_in_a_subfolder_workspace() {
    let env = Env::new();
    env.write("sub/inside.txt", "in\n");
    env.commit("more");
    env.write("sub/inside.txt", "changed\n");
    let workspace = env
        .manager
        .create_workspace(NewWorkspace {
            repo_id: env.project.clone(),
            feature_id: None,
            name: Some("Sub".into()),
            kind: WorkspaceKind::Plain,
            path: Some(env.root.join("sub").to_string_lossy().into()),
        })
        .unwrap();
    assert_eq!(
        texts(
            env.manager
                .file_sides(&workspace.id, "sub/inside.txt", None, Side::Unstaged)
                .unwrap()
        ),
        ("in\n".into(), "changed\n".into())
    );
}

#[test]
fn sides_match_the_working_tree_with_autocrlf() {
    let env = Env::new();
    env.git(&["config", "core.autocrlf", "true"]);
    env.write("tracked file.txt", "one\r\nTWO\r\nthree\r\n");
    // Plain `cat-file blob` would give LF here, and every line would differ.
    assert_eq!(
        sides(&env, "tracked file.txt", None),
        (
            "one\r\ntwo\r\nthree\r\n".into(),
            "one\r\nTWO\r\nthree\r\n".into()
        )
    );
}

#[test]
fn sides_fall_back_when_a_side_is_too_big_or_not_text() {
    let env = Env::new();
    let limit = 1024 * 1024;
    env.write("at limit.txt", &"x".repeat(limit));
    assert_eq!(sides(&env, "at limit.txt", None).1.len(), limit);
    env.write("big.txt", &"x".repeat(limit + 1));
    assert!(no_preview(&env, "big.txt").contains("1 MiB"));
    env.commit("big");
    // Only the committed side is too big now.
    env.write("big.txt", "small\n");
    assert!(no_preview(&env, "big.txt").contains("1 MiB"));

    std::fs::write(env.root.join("zeros.txt"), b"text\0more\n").unwrap();
    assert!(no_preview(&env, "zeros.txt").contains("binary"));
    std::fs::write(env.root.join("latin.txt"), b"caf\xe9\n").unwrap();
    assert!(no_preview(&env, "latin.txt").contains("UTF-8"));
    env.commit("not text");
    env.write("latin.txt", "cafe\n");
    assert!(no_preview(&env, "latin.txt").contains("UTF-8"));
}

#[test]
fn hunks_are_the_ones_git_reports() {
    let env = Env::new();
    make_changes(&env);
    assert_eq!(
        hunks(&env, "tracked file.txt", None),
        [hunk(2, 1, 2, 1), hunk(3, 0, 4, 1)]
    );
    // One side empty: all of the other side is the change, so there's nothing to report.
    assert_eq!(hunks(&env, "gone.txt", None), []);
    assert_eq!(hunks(&env, "untracked.txt", None), []);
    env.write("new name.txt", "moved\nlines\nhere\nand edited\n");
    assert_eq!(
        hunks(&env, "new name.txt", Some("old name.txt")),
        [hunk(3, 0, 4, 1)]
    );
    // A stale old name isn't a rename, and its deletion must not count towards this file's hunks.
    env.write("tracked file.txt", "one\nTWO\nthree\n");
    assert_eq!(
        hunks(&env, "tracked file.txt", Some("gone.txt")),
        [hunk(2, 1, 2, 1)]
    );
}

#[test]
fn hunks_count_the_lines_in_the_sides() {
    let env = Env::new();
    // A last line with no newline is still a line.
    env.write("tracked file.txt", "one\ntwo\nthree");
    assert_eq!(hunks(&env, "tracked file.txt", None), [hunk(3, 1, 3, 1)]);

    // With autocrlf, only the line that changed, in both sides' CRLF.
    env.git(&["checkout", "--", "tracked file.txt"]);
    env.git(&["config", "core.autocrlf", "true"]);
    env.write("tracked file.txt", "one\r\nTWO\r\nthree\r\n");
    assert_eq!(hunks(&env, "tracked file.txt", None), [hunk(2, 1, 2, 1)]);
    env.git(&["config", "core.autocrlf", "false"]);

    // Line endings changed on some lines: those count, as they do in Git's own numbers.
    env.write("tracked file.txt", "one\r\ntwo\nTHREE\n");
    assert_eq!(
        hunks(&env, "tracked file.txt", None),
        [hunk(1, 1, 1, 1), hunk(3, 1, 3, 1)]
    );
}

#[test]
fn hunks_ignore_config_that_would_shift_their_lines() {
    let env = Env::new();
    let marker = env.dir.join("textconv ran");
    env.git(&["config", "diff.interHunkContext", "10"]);
    env.git(&["config", "diff.context", "10"]);
    env.git(&[
        "config",
        "diff.conv.textconv",
        &format!("touch '{}'; echo a; echo b; cat", marker.display()),
    ]);
    env.write(".gitattributes", "*.conv diff=conv\n");
    let lines: Vec<String> = (0..20).map(|i| format!("line {i}\n")).collect();
    env.write("data.conv", &lines.concat());
    env.commit("conv");
    let mut edited = lines.clone();
    edited[2] = "two\n".into();
    edited[5] = "five\n".into();
    env.write("data.conv", &edited.concat());
    assert_eq!(
        hunks(&env, "data.conv", None),
        [hunk(3, 1, 3, 1), hunk(6, 1, 6, 1)]
    );
    assert!(!marker.exists());
}

#[test]
fn sides_fall_back_when_git_has_no_hunks_or_lines_disagree() {
    let env = Env::new();
    env.write(".gitattributes", "*.nodiff -diff\n");
    env.write("data.nodiff", "text\n");
    env.commit("attributes");
    env.write("data.nodiff", "changed\n");
    assert!(no_preview(&env, "data.nodiff").contains("as text"));
    env.write("tracked file.txt", "one\rtwo\nthree\n");
    assert!(no_preview(&env, "tracked file.txt").contains("line endings"));
}

#[test]
fn big_changes_stay_available_up_to_the_hunk_limit() {
    let env = Env::new();
    // Every line of a 1 MiB file changed: a patch far over its own limit, and one hunk.
    let lines = 1024 * 1024 / 16;
    let text = |prefix: &str| -> String {
        (0..lines)
            .map(|i| format!("{prefix}{i:<10}\n"))
            .collect::<String>()
    };
    env.write("rewrite.txt", &text("old "));
    env.commit("rewrite");
    env.write("rewrite.txt", &text("new "));
    assert_eq!(
        hunks(&env, "rewrite.txt", None),
        [hunk(1, lines as u32, 1, lines as u32)]
    );

    // Scattered edits, one at a time, past the limit.
    let many = |changed: usize| -> String {
        (0..60_000)
            .map(|i| {
                if i % 2 == 0 && i / 2 < changed {
                    format!("changed {i}\n")
                } else {
                    format!("{i}\n")
                }
            })
            .collect::<String>()
    };
    env.write("many.txt", &many(0));
    env.commit("many");
    env.write("many.txt", &many(20_000));
    assert_eq!(hunks(&env, "many.txt", None).len(), 20_000);
    env.write("many.txt", &many(20_001));
    assert!(no_preview(&env, "many.txt").contains("Too much changed"));
}

#[test]
fn sides_fall_back_when_nothing_would_show_as_changed() {
    let env = Env::new();
    env.write("tracked file.txt", "one\r\ntwo\r\nthree\r\n");
    assert!(no_preview(&env, "tracked file.txt").contains("line endings"));
    env.git(&["mv", "old name.txt", "new name.txt"]);
    let renamed = env
        .manager
        .file_sides(
            &env.workspace,
            "new name.txt",
            Some("old name.txt"),
            Side::Staged,
        )
        .unwrap();
    assert!(matches!(renamed, FileSides::Unavailable { .. }));
    env.write("empty.txt", "");
    assert!(matches!(
        env.manager
            .file_sides(&env.workspace, "empty.txt", None, Side::Unstaged)
            .unwrap(),
        FileSides::Unavailable { .. }
    ));
}

#[cfg(unix)]
#[test]
fn sides_fall_back_for_a_mode_change() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let file = env.root.join("tracked file.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(no_preview(&env, "tracked file.txt").contains("mode"));
    // With an edit as well, the sides are shown.
    env.write("tracked file.txt", "edited\n");
    assert_eq!(sides(&env, "tracked file.txt", None).1, "edited\n");
}

#[test]
fn sides_never_run_a_filter() {
    let env = Env::new();
    let marker = env.dir.join("smudge ran");
    env.git(&[
        "config",
        "filter.fake.smudge",
        &format!("touch '{}'; cat", marker.display()),
    ]);
    env.write(".gitattributes", "*.fake filter=fake\n*.off -filter\n");
    env.write("data.fake", "pointer\n");
    env.write("plain.off", "plain\n");
    env.commit("filtered");
    env.write("data.fake", "changed\n");
    env.write("plain.off", "changed\n");
    assert!(no_preview(&env, "data.fake").contains("filter (fake)"));
    assert!(!marker.exists());
    // `-filter` turns it off, so this one has sides.
    assert_eq!(sides(&env, "plain.off", None).0, "plain\n");
    assert!(!marker.exists());

    // The filter on a rename's old name counts too.
    env.git(&["mv", "data.fake", "renamed.txt"]);
    let renamed = env
        .manager
        .file_sides(
            &env.workspace,
            "renamed.txt",
            Some("data.fake"),
            Side::Staged,
        )
        .unwrap();
    assert!(
        matches!(renamed, FileSides::Unavailable { .. }),
        "{renamed:?}"
    );
    assert!(!marker.exists());
}

#[test]
fn sides_only_read_what_git_reports() {
    let env = Env::new();
    env.write(".gitignore", "ignored.txt\n");
    env.write("ignored.txt", "secret\n");
    for path in ["ignored.txt", ".git/config", "does-not-exist.txt"] {
        assert!(no_preview(&env, path).contains("no changes"), "{path}");
    }
    let absolute = env.root.join("tracked file.txt");
    for path in [
        absolute.to_str().unwrap(),
        "../outside.txt",
        "sub/../tracked file.txt",
        "",
    ] {
        let message = env
            .manager
            .file_sides(&env.workspace, path, None, Side::Unstaged)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("Not a file in this repository"),
            "{message}"
        );
    }
}

#[test]
fn sides_fall_back_for_a_nested_repository() {
    let env = Env::new();
    let nested = env.root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    run(&nested, &["init", "--initial-branch=main"]);
    run(&nested, &["config", "user.name", "Test"]);
    run(&nested, &["config", "user.email", "test@example.invalid"]);
    std::fs::write(nested.join("z.txt"), "z\n").unwrap();
    run(&nested, &["add", "."]);
    run(&nested, &["commit", "-m", "nested"]);
    assert!(no_preview(&env, "nested/").contains("regular file"));
}

#[cfg(unix)]
#[test]
fn sides_do_not_follow_symlinks() {
    let env = Env::new();
    let outside = env.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "secret\n").unwrap();
    std::os::unix::fs::symlink(&outside, env.root.join("folder-link")).unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), env.root.join("file-link")).unwrap();

    assert!(
        env.manager
            .file_sides(
                &env.workspace,
                "folder-link/secret.txt",
                None,
                Side::Unstaged
            )
            .unwrap_err()
            .to_string()
            .contains("Not a file")
    );
    // Untracked: `git diff` doesn't list it, so this is the on-disk check.
    assert!(no_preview(&env, "file-link").contains("regular file"));
    env.commit("links");
    std::fs::remove_file(env.root.join("file-link")).unwrap();
    std::os::unix::fs::symlink(env.dir.join("elsewhere"), env.root.join("file-link")).unwrap();
    // Tracked: Git's mode says it's a link.
    assert!(no_preview(&env, "file-link").contains("Symlinks"));
    std::fs::remove_file(env.root.join("file-link")).unwrap();
    env.write("file-link", "now a file\n");
    assert!(no_preview(&env, "file-link").contains("Symlinks"));
}

#[test]
fn the_file_list_stops_at_its_limit() {
    let env = Env::new();
    for i in 0..2005 {
        env.write(&format!("many/{i:04}.txt"), "x\n");
    }
    let changes = env.changes();
    assert_eq!(changes.total_unstaged, 2005);
    assert_eq!(changes.unstaged.len(), 2000);
}
