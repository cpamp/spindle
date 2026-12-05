//! Stage, unstage, commit and branch actions on real repositories, through the session manager like
//! the app does. Setup uses the same argument-array process boundary as production.
use spindle_lib::agents::configuration::{NewAgent, StartMode};
use spindle_lib::agents::hierarchy::{NewRepo, NewWorkspace};
use spindle_lib::agents::worktrees::{GuardedAction, NewWorktree};
use spindle_lib::agents::{SessionEvents, SessionManager, providers::ProviderRegistry};
use spindle_lib::domain::{ProviderId, SessionInfo, SessionStatus, Workspace, WorkspaceKind};
use spindle_lib::git::Git;
use spindle_lib::git::changes::WorkspaceChanges;
use spindle_lib::storage::Store;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
        env.write("file.txt", "one\n");
        env.write("old name.txt", "moved\nlines\nhere\n");
        env.git(&["add", "."]);
        env.git(&["commit", "-m", "initial"]);
        env
    }

    /// A repository with no commits yet.
    fn uncommitted() -> Self {
        let dir = std::env::temp_dir().join(format!("ao git actions {}", uuid::Uuid::new_v4()));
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

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        run(&self.root, args)
    }

    fn hook(&self, name: &str, script: &str) {
        let path = self.root.join(".git/hooks").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn changes(&self) -> WorkspaceChanges {
        self.manager
            .workspace_changes(&self.workspace)
            .unwrap()
            .unwrap()
    }

    /// Which lists the file is on, in the words of the old checkbox.
    fn staged(&self, path: &str) -> Option<Staged> {
        let changes = self.changes();
        let on =
            |files: &[spindle_lib::git::changes::FileChange]| files.iter().any(|f| f.path == path);
        match (on(&changes.staged), on(&changes.unstaged)) {
            (true, true) => Some(Staged::Some),
            (true, false) => Some(Staged::All),
            (false, true) => Some(Staged::None),
            (false, false) => panic!("{path} isn't listed"),
        }
    }

    fn stage(&self, paths: &[&str]) {
        self.manager
            .stage_paths(
                &self.workspace,
                paths.iter().map(|p| p.to_string()).collect(),
            )
            .unwrap();
    }

    fn unstage(&self, paths: &[&str]) {
        self.manager
            .unstage_paths(
                &self.workspace,
                paths.iter().map(|p| p.to_string()).collect(),
            )
            .unwrap();
    }

    fn commit_error(&self, message: &str) -> String {
        self.manager
            .commit(&self.workspace, message.into())
            .unwrap_err()
            .to_string()
    }

    fn branch(&self) -> String {
        self.git(&["rev-parse", "--abbrev-ref", "HEAD"])
            .trim()
            .to_string()
    }

    fn saved_branch(&self) -> Option<String> {
        self.manager
            .tree()
            .unwrap()
            .workspaces
            .into_iter()
            .find(|w| w.id == self.workspace)
            .unwrap()
            .branch
    }

    fn side_branch(&self, name: &str, file: &str, content: &str) {
        self.git(&["switch", "-c", name]);
        self.write(file, content);
        self.git(&["add", "."]);
        self.git(&["commit", "-m", name]);
        self.git(&["switch", "main"]);
    }

    /// An idle shell agent running in the workspace.
    fn start_agent(&self, workspace: &str) -> u64 {
        let agent = self
            .manager
            .create_agent(NewAgent {
                name: "shell-1".into(),
                provider: ProviderId::Custom,
                workspace_id: workspace.into(),
                executable: Some(if cfg!(windows) { "cmd.exe" } else { "sh" }.into()),
                extra_args: if cfg!(windows) {
                    vec!["/d".into(), "/q".into()]
                } else {
                    vec![]
                },
                env_overrides: BTreeMap::new(),
                organizer_mcp_enabled: false,
            })
            .unwrap();
        self.manager
            .start_agent(&agent.id, StartMode::New)
            .unwrap()
            .id
    }

    fn stop(&self, session: u64) {
        self.manager.stop(session).unwrap();
        let until = Instant::now() + Duration::from_secs(15);
        while self
            .manager
            .list()
            .iter()
            .any(|s| !matches!(s.status, SessionStatus::Exited { .. }))
        {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn subfolder_workspace(&self) -> Workspace {
        let folder = self.root.join("sub");
        std::fs::create_dir_all(&folder).unwrap();
        self.manager
            .create_workspace(NewWorkspace {
                repo_id: self.project.clone(),
                feature_id: None,
                name: Some("Sub".into()),
                kind: WorkspaceKind::Plain,
                path: Some(folder.to_string_lossy().into()),
            })
            .unwrap()
    }

    /// Runs `during` while a slow hook holds the workspace busy, and returns its Git action's result.
    fn with_slow_commit(&self, during: impl FnOnce()) -> Result<String, String> {
        self.write("file.txt", "changed\n");
        self.stage(&["file.txt"]);
        let started = self.root.join("hook-started");
        self.hook(
            "pre-commit",
            "touch \"$(git rev-parse --show-toplevel)/hook-started\"\nsleep 3",
        );
        std::thread::scope(|scope| {
            let manager = self.manager.clone();
            let workspace = self.workspace.clone();
            let commit = scope.spawn(move || {
                manager
                    .commit(&workspace, "slow".into())
                    .map_err(|e| e.to_string())
            });
            let until = Instant::now() + Duration::from_secs(15);
            while !started.exists() {
                assert!(Instant::now() < until, "the hook never started");
                std::thread::sleep(Duration::from_millis(10));
            }
            during();
            commit.join().unwrap()
        })
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Staged {
    All,
    Some,
    None,
}

fn run(path: &Path, args: &[&str]) -> String {
    String::from_utf8(Git::run_at(path, args).unwrap()).unwrap()
}

#[test]
fn stage_and_unstage_follow_the_checkbox_states() {
    let env = Env::new();
    env.write("file.txt", "two\n");
    assert_eq!(env.staged("file.txt"), Some(Staged::None));
    env.stage(&["file.txt"]);
    assert_eq!(env.staged("file.txt"), Some(Staged::All));
    assert_eq!(env.changes().total_staged, 1);
    env.write("file.txt", "three\n");
    assert_eq!(env.staged("file.txt"), Some(Staged::Some));
    env.stage(&["file.txt"]);
    assert_eq!(env.staged("file.txt"), Some(Staged::All));
    env.unstage(&["file.txt"]);
    assert_eq!(env.staged("file.txt"), Some(Staged::None));
    assert_eq!(env.read("file.txt"), "three\n");
    assert_eq!(env.changes().total_staged, 0);
}

#[test]
fn stage_handles_untracked_deleted_and_spaced_names() {
    let env = Env::new();
    env.write("dir with space/ü new.txt", "x\n");
    std::fs::remove_file(env.root.join("file.txt")).unwrap();
    env.stage(&["dir with space/ü new.txt", "file.txt"]);
    let status = env.git(&["-c", "core.quotepath=off", "status", "--short"]);
    assert!(
        status.contains("A  \"dir with space/ü new.txt\""),
        "{status}"
    );
    assert!(status.contains("D  file.txt"), "{status}");
    env.unstage(&["dir with space/ü new.txt", "file.txt"]);
    let status = env.git(&["-c", "core.quotepath=off", "status", "--short"]);
    assert!(status.contains("?? \"dir with space/\""), "{status}");
    assert!(status.contains(" D file.txt"), "{status}");
}

#[test]
fn rename_paths_stage_and_unstage_in_every_state() {
    let env = Env::new();
    // `git mv` plus an edit: the old name is in neither the index nor the folder.
    env.git(&["mv", "old name.txt", "new name.txt"]);
    env.write("new name.txt", "moved\nlines\nhere\nedited\n");
    assert_eq!(env.staged("new name.txt"), Some(Staged::Some));
    env.stage(&["new name.txt", "old name.txt"]);
    assert_eq!(env.staged("new name.txt"), Some(Staged::All));
    env.unstage(&["new name.txt", "old name.txt"]);
    let status = env.git(&["status", "--short"]);
    assert!(status.contains(" D \"old name.txt\""), "{status}");
    assert!(status.contains("?? \"new name.txt\""), "{status}");
    // The same again from a plain `mv`, where the old name is still in the index.
    env.stage(&["new name.txt", "old name.txt"]);
    assert_eq!(env.staged("new name.txt"), Some(Staged::All));
    let renamed = env.changes().staged[0].clone();
    assert_eq!(renamed.status, "R");
    assert_eq!(renamed.original_path.as_deref(), Some("old name.txt"));
}

#[test]
fn unstaging_works_with_no_commits_even_on_a_file_edited_since() {
    let env = Env::uncommitted();
    env.write("first.txt", "one\n");
    env.stage(&["first.txt"]);
    assert_eq!(env.staged("first.txt"), Some(Staged::All));
    // `git rm --cached`, the plan's choice here, refuses this file.
    env.write("first.txt", "two\n");
    env.unstage(&["first.txt"]);
    assert_eq!(env.staged("first.txt"), Some(Staged::None));
    assert_eq!(env.read("first.txt"), "two\n");
}

#[cfg(unix)] // `*` isn't valid in a Windows file name.
#[test]
fn staging_a_literal_star_leaves_the_file_it_would_match_alone() {
    let env = Env::new();
    env.write("a*b.txt", "star\n");
    env.write("aXb.txt", "plain\n");
    env.stage(&["a*b.txt"]);
    assert_eq!(env.staged("a*b.txt"), Some(Staged::All));
    assert_eq!(env.staged("aXb.txt"), Some(Staged::None));
    env.stage(&["aXb.txt"]);
    env.unstage(&["a*b.txt"]);
    assert_eq!(env.staged("a*b.txt"), Some(Staged::None));
    assert_eq!(env.staged("aXb.txt"), Some(Staged::All));
}

#[test]
fn paths_from_the_frontend_are_validated_before_git_sees_them() {
    let env = Env::new();
    env.write("file.txt", "two\n");
    for path in ["../outside.txt", "/etc/passwd", ""] {
        for result in [
            env.manager
                .stage_paths(&env.workspace, vec!["file.txt".into(), path.into()]),
            env.manager
                .unstage_paths(&env.workspace, vec!["file.txt".into(), path.into()]),
        ] {
            let error = result.unwrap_err().to_string();
            assert!(error.contains("Not a file in this repository"), "{error}");
        }
    }
    assert!(
        env.manager
            .stage_paths(&env.workspace, vec![])
            .unwrap_err()
            .to_string()
            .contains("Choose a file")
    );
    // Nothing was staged by the commands that named a good path too.
    assert_eq!(env.staged("file.txt"), Some(Staged::None));
}

#[test]
fn a_subfolder_workspace_uses_repo_root_paths() {
    let env = Env::new();
    let sub = env.subfolder_workspace();
    env.write("file.txt", "two\n");
    env.manager
        .stage_paths(&sub.id, vec!["file.txt".into()])
        .unwrap();
    assert_eq!(env.staged("file.txt"), Some(Staged::All));
    env.manager
        .commit(&sub.id, "from a subfolder".into())
        .unwrap();
    assert!(
        env.git(&["log", "-1", "--format=%s"])
            .contains("from a subfolder")
    );
}

#[test]
fn commit_stores_the_message_literally_and_reports_a_summary() {
    let env = Env::new();
    env.write("file.txt", "two\n");
    env.stage(&["file.txt"]);
    let message = "-starts with a dash\n\n#42 is not a comment here\n\tü body";
    let summary = env.manager.commit(&env.workspace, message.into()).unwrap();
    assert!(summary.contains("-starts with a dash"), "{summary}");
    let stored = env.git(&["log", "-1", "--format=%B"]);
    assert_eq!(stored.trim_end(), message);
    let changes = env.changes();
    assert!(changes.staged.is_empty() && changes.unstaged.is_empty());
}

#[test]
fn commit_with_no_commits_yet_creates_the_first_one() {
    let env = Env::uncommitted();
    env.write("first.txt", "one\n");
    env.stage(&["first.txt"]);
    env.manager.commit(&env.workspace, "first".into()).unwrap();
    assert!(env.changes().head.is_some());
}

#[test]
fn commit_failures_read_clearly() {
    let env = Env::new();
    // Git explains this one on stdout, with nothing on stderr.
    env.write("file.txt", "two\n");
    let error = env.commit_error("nothing staged");
    assert!(error.contains("no changes added to commit"), "{error}");
    for empty in ["", "  \n\t\n"] {
        assert_eq!(env.commit_error(empty), "Enter a commit message.");
    }
    assert!(env.commit_error("nul\0byte").contains("NUL"));

    env.stage(&["file.txt"]);
    env.hook(
        "pre-commit",
        "echo from stdout of the hook\necho from stderr of the hook >&2\nexit 1",
    );
    let error = env.commit_error("refused by the hook");
    assert!(error.contains("from stdout of the hook"), "{error}");
    assert!(error.contains("from stderr of the hook"), "{error}");
    assert_eq!(env.git(&["log", "--format=%s"]).lines().count(), 1);
    // The failure released the workspace.
    std::fs::remove_file(env.root.join(".git/hooks/pre-commit")).unwrap();
    env.manager.commit(&env.workspace, "now".into()).unwrap();
}

#[test]
fn an_index_lock_shows_gits_error_and_is_left_alone() {
    let env = Env::new();
    env.write("file.txt", "two\n");
    let lock = env.root.join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    let error = env
        .manager
        .stage_paths(&env.workspace, vec!["file.txt".into()])
        .unwrap_err()
        .to_string();
    assert!(error.contains("index.lock"), "{error}");
    assert!(lock.exists());
}

#[test]
fn conflicts_are_reported() {
    let env = Env::new();
    env.side_branch("side", "file.txt", "side\n");
    env.write("file.txt", "main\n");
    env.git(&["add", "."]);
    env.git(&["commit", "-m", "main"]);
    assert!(!env.changes().conflicts);
    assert!(Git::run_at(&env.root, &["merge", "side"]).is_err());
    assert!(env.changes().conflicts);
    assert_eq!(env.changes().unstaged[0].status, "U");
    let error = env.commit_error("during a conflict");
    assert!(error.contains("unmerged"), "{error}");
}

#[test]
fn switch_moves_to_a_local_branch_and_saves_it() {
    let env = Env::new();
    env.side_branch("feature/slash", "other.txt", "x\n");
    let outcome = env
        .manager
        .switch_branch(&env.workspace, "feature/slash", false)
        .unwrap();
    assert_eq!(outcome, GuardedAction::Done);
    assert_eq!(env.branch(), "feature/slash");
    assert_eq!(env.saved_branch().as_deref(), Some("feature/slash"));
    assert!(env.root.join("other.txt").exists());
}

#[test]
fn switch_refuses_a_remote_only_name_tags_and_shorthand() {
    let env = Env::new();
    let remote = Env::new();
    remote.side_branch("rem", "r.txt", "r\n");
    env.git(&["remote", "add", "origin", &remote.root.to_string_lossy()]);
    env.git(&["fetch", "origin"]);
    env.git(&["tag", "v1"]);
    let before = env.git(&["for-each-ref", "refs/heads/"]);
    for name in ["rem", "v1", "HEAD", "@{-1}", "-c", ""] {
        assert!(
            env.manager
                .switch_branch(&env.workspace, name, true)
                .is_err(),
            "{name} was accepted"
        );
    }
    assert_eq!(env.git(&["for-each-ref", "refs/heads/"]), before);
    assert_eq!(env.branch(), "main");
    assert_eq!(env.saved_branch(), None);
}

#[test]
fn switch_refuses_when_changes_would_be_overwritten_and_changes_nothing() {
    let env = Env::new();
    env.side_branch("side", "file.txt", "side\n");
    env.write("file.txt", "dirty\n");
    let error = env
        .manager
        .switch_branch(&env.workspace, "side", true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("would be overwritten"), "{error}");
    assert_eq!(env.branch(), "main");
    assert_eq!(env.read("file.txt"), "dirty\n");
    assert_eq!(env.saved_branch(), None);
}

#[test]
fn a_live_session_requires_confirmation_each_time() {
    let env = Env::new();
    env.side_branch("side", "other.txt", "x\n");
    // In a subfolder of the work tree: switching changes those files too.
    let sub = env.subfolder_workspace();
    let session = env.start_agent(&sub.id);
    let outcome = env
        .manager
        .switch_branch(&env.workspace, "side", false)
        .unwrap();
    assert_eq!(
        outcome,
        GuardedAction::AgentsRunning {
            agents: vec!["shell-1".into()]
        }
    );
    assert_eq!(env.branch(), "main");
    // Asking released the work tree, and confirming goes ahead.
    assert_eq!(
        env.manager
            .switch_branch(&env.workspace, "side", true)
            .unwrap(),
        GuardedAction::Done
    );
    assert_eq!(env.branch(), "side");
    // A new branch changes no working files, so it doesn't ask.
    env.manager
        .create_branch(&env.workspace, "another")
        .unwrap();
    assert_eq!(env.branch(), "another");
    env.stop(session);
    assert_eq!(
        env.manager
            .switch_branch(&env.workspace, "side", false)
            .unwrap(),
        GuardedAction::Done
    );
}

#[test]
fn create_branch_validates_and_saves() {
    let env = Env::new();
    env.manager
        .create_branch(&env.workspace, "feature/new")
        .unwrap();
    assert_eq!(env.branch(), "feature/new");
    assert_eq!(env.saved_branch().as_deref(), Some("feature/new"));
    for bad in ["-x", "HEAD", "@{-1}", "has space", ""] {
        assert!(
            env.manager.create_branch(&env.workspace, bad).is_err(),
            "{bad}"
        );
    }
    let error = env
        .manager
        .create_branch(&env.workspace, "main")
        .unwrap_err()
        .to_string();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(env.branch(), "feature/new");
    assert_eq!(env.saved_branch().as_deref(), Some("feature/new"));
}

#[test]
fn create_branch_works_with_no_commits() {
    let env = Env::uncommitted();
    env.manager.create_branch(&env.workspace, "first").unwrap();
    assert_eq!(env.changes().branch.as_deref(), Some("first"));
}

#[test]
fn branch_choices_say_where_a_branch_is_checked_out() {
    let env = Env::new();
    env.git(&["branch", "free"]);
    let saved = env
        .manager
        .create_worktree(NewWorktree {
            repo_id: env.project.clone(),
            feature_id: None,
            name: Some("Saved tree".into()),
            branch: "in-saved".into(),
            new_branch: true,
            base_branch: None,
            path: Some(env.dir.join("saved").to_string_lossy().into()),
        })
        .unwrap();
    let unsaved = env.dir.join("unsaved");
    env.git(&[
        "worktree",
        "add",
        "-b",
        "in-unsaved",
        &unsaved.to_string_lossy(),
    ]);

    let choices = env.manager.workspace_branches(&env.workspace).unwrap();
    let choice = |name: &str| choices.iter().find(|c| c.name == name).unwrap();
    assert!(choice("main").current);
    assert_eq!(choice("main").checked_out_in, None);
    assert!(!choice("free").current);
    assert_eq!(choice("free").checked_out_in, None);
    assert_eq!(
        choice("in-saved").checked_out_in.as_deref(),
        Some("Saved tree")
    );
    let elsewhere = choice("in-unsaved").checked_out_in.clone().unwrap();
    assert!(git_same(&elsewhere, &unsaved), "{elsewhere}");

    // From inside that worktree, its branch is current and the main one is elsewhere.
    let choices = env.manager.workspace_branches(&saved.id).unwrap();
    assert!(choices.iter().any(|c| c.name == "in-saved" && c.current));
    assert_eq!(
        choices
            .iter()
            .find(|c| c.name == "main")
            .unwrap()
            .checked_out_in
            .as_deref(),
        Some("root")
    );
    // Git refuses it anyway; the menu only explains it sooner.
    let error = env
        .manager
        .switch_branch(&env.workspace, "in-saved", true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("already"), "{error}");
}

fn git_same(a: &str, b: &Path) -> bool {
    spindle_lib::git::same_path(a, &b.to_string_lossy())
}

#[test]
fn a_second_action_is_refused_while_a_slow_hook_runs_then_allowed() {
    let env = Env::new();
    env.side_branch("side", "other.txt", "x\n");
    let sub = env.subfolder_workspace();
    let commit = env.with_slow_commit(|| {
        let busy = "Another Git action is running here.";
        let refused = |result: Result<(), String>| assert_eq!(result.unwrap_err(), busy);
        let text = |e: spindle_lib::agents::SessionError| e.to_string();
        let m = &env.manager;
        let w = &env.workspace;
        refused(m.commit(w, "second".into()).map(drop).map_err(text));
        refused(m.switch_branch(w, "side", true).map(drop).map_err(text));
        refused(m.create_branch(w, "new").map_err(text));
        // Another workspace in the same work tree shares the guard.
        refused(m.commit(&sub.id, "third".into()).map(drop).map_err(text));
    });
    assert!(commit.unwrap().contains("slow"));
    assert_eq!(env.branch(), "main");
    env.manager
        .switch_branch(&env.workspace, "side", true)
        .unwrap();
}

#[test]
fn staging_waits_for_a_commit_instead_of_failing_and_is_never_listed() {
    let env = Env::new();
    env.write("other.txt", "x\n");
    let mut waited = Duration::ZERO;
    let commit = env.with_slow_commit(|| {
        let started = Instant::now();
        env.stage(&["other.txt"]);
        waited = started.elapsed();
        assert!(env.manager.git_operations().is_empty());
    });
    assert!(commit.unwrap().contains("slow"));
    assert!(waited > Duration::from_secs(1), "waited {waited:?}");
    // After the commit, so `other.txt` is staged and not committed.
    assert_eq!(env.staged("other.txt"), Some(Staged::All));
    assert!(!env.git(&["show", "--stat", "HEAD"]).contains("other.txt"));
}

#[test]
fn agent_starts_and_reads_continue_while_a_slow_hook_runs() {
    let env = Env::new();
    let mut session = None;
    let commit = env.with_slow_commit(|| {
        let started = Instant::now();
        session = Some(env.start_agent(&env.workspace));
        assert!(env.changes().total_staged >= 1);
        env.manager.workspace_git(&env.workspace).unwrap();
        env.manager.workspace_branches(&env.workspace).unwrap();
        env.manager.repo_git(&env.project).unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "took {:?} against a 3 s hook",
            started.elapsed()
        );
    });
    commit.unwrap();
    env.stop(session.unwrap());
}

#[test]
fn a_slow_post_checkout_hook_on_a_new_branch_does_not_block_agent_starts() {
    let env = Env::new();
    env.hook(
        "post-checkout",
        "touch \"$(git rev-parse --show-toplevel)/hook-started\"\nsleep 3",
    );
    std::thread::scope(|scope| {
        let manager = env.manager.clone();
        let workspace = env.workspace.clone();
        let create = scope.spawn(move || manager.create_branch(&workspace, "new"));
        let until = Instant::now() + Duration::from_secs(15);
        while !env.root.join("hook-started").exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(10));
        }
        let started = Instant::now();
        let session = env.start_agent(&env.workspace);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            env.manager
                .commit(&env.workspace, "x".into())
                .unwrap_err()
                .to_string()
                .contains("Another Git action")
        );
        create.join().unwrap().unwrap();
        env.stop(session);
    });
    assert_eq!(env.branch(), "new");
}

#[test]
fn removing_a_worktree_is_refused_while_a_git_action_runs_in_it() {
    let env = Env::new();
    let tree = env
        .manager
        .create_worktree(NewWorktree {
            repo_id: env.project.clone(),
            feature_id: None,
            name: None,
            branch: "tree".into(),
            new_branch: true,
            base_branch: None,
            path: Some(env.dir.join("tree").to_string_lossy().into()),
        })
        .unwrap();
    let preview = env.manager.preview_worktree_removal(&tree.id).unwrap();
    let tree_root = PathBuf::from(&tree.path);
    std::fs::write(tree_root.join("file.txt"), "changed\n").unwrap();
    let common = env.root.join(".git/hooks/pre-commit");
    std::fs::write(
        &common,
        "#!/bin/sh\ntouch \"$(git rev-parse --show-toplevel)/hook-started\"\nsleep 3\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&common, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    env.manager
        .stage_paths(&tree.id, vec!["file.txt".into()])
        .unwrap();
    std::thread::scope(|scope| {
        let manager = env.manager.clone();
        let id = tree.id.clone();
        let commit = scope.spawn(move || manager.commit(&id, "slow".into()));
        let until = Instant::now() + Duration::from_secs(15);
        while !tree_root.join("hook-started").exists() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(10));
        }
        let error = env
            .manager
            .preview_worktree_removal(&tree.id)
            .unwrap_err()
            .to_string();
        assert!(error.contains("A Git action is running"), "{error}");
        let error = env
            .manager
            .remove_worktree(spindle_lib::agents::worktrees::RemoveWorktree {
                preview,
                confirm_changes: true,
                delete_branch: false,
                confirm_unmerged_branch: false,
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("A Git action is running"), "{error}");
        assert!(tree_root.exists());
        // The main work tree has its own guard.
        env.manager
            .stage_paths(&env.workspace, vec!["file.txt".into()])
            .unwrap();
        commit.join().unwrap().unwrap();
    });
    // Removable again once it's finished.
    let preview = env.manager.preview_worktree_removal(&tree.id).unwrap();
    assert_eq!(preview.workspace_id, tree.id);
}

/// A bare remote plus a second checkout; all network tests stay on local disk.
fn remote(env: &Env, name: &str) -> (PathBuf, PathBuf) {
    let bare = env.dir.join(format!("{name}.git"));
    run(
        &env.dir,
        &[
            "init",
            "--bare",
            "--initial-branch=main",
            &bare.to_string_lossy(),
        ],
    );
    env.git(&["remote", "add", name, &bare.to_string_lossy()]);
    env.manager.push(&env.workspace).unwrap();
    let peer = env.dir.join(format!("{name} peer"));
    run(
        &env.dir,
        &["clone", &bare.to_string_lossy(), &peer.to_string_lossy()],
    );
    run(&peer, &["config", "user.name", "Peer"]);
    run(&peer, &["config", "user.email", "peer@example.invalid"]);
    run(&peer, &["config", "commit.gpgsign", "false"]);
    (bare, peer)
}

fn peer_commit(peer: &Path, path: &str) {
    std::fs::write(peer.join(path), "from peer\n").unwrap();
    run(peer, &["add", "--", path]);
    run(peer, &["commit", "-m", path]);
    run(peer, &["push"]);
}

#[test]
fn first_push_sets_upstream_and_fetch_only_updates_tracking_refs() {
    let env = Env::new();
    let (_, peer) = remote(&env, "origin");
    assert_eq!(env.changes().upstream.as_deref(), Some("origin/main"));
    peer_commit(&peer, "from-peer.txt");
    let before = env.git(&["rev-parse", "HEAD"]);
    env.manager.fetch(&env.workspace).unwrap();
    assert_eq!(env.changes().behind, Some(1));
    assert_eq!(env.git(&["rev-parse", "HEAD"]), before);
    assert!(!env.root.join("from-peer.txt").exists());
    env.manager.pull(&env.workspace, false).unwrap();
    assert_eq!(env.read("from-peer.txt"), "from peer\n");
    assert_eq!(env.changes().behind, Some(0));
}

#[test]
fn fetch_updates_every_remote_not_only_the_current_branchs() {
    let env = Env::new();
    let (_, origin_peer) = remote(&env, "origin");
    let second = env.dir.join("second.git");
    run(
        &env.dir,
        &[
            "init",
            "--bare",
            "--initial-branch=main",
            &second.to_string_lossy(),
        ],
    );
    env.git(&["remote", "add", "second", &second.to_string_lossy()]);
    env.git(&["push", "second", "main"]);
    let second_peer = env.dir.join("second peer");
    run(
        &env.dir,
        &[
            "clone",
            &second.to_string_lossy(),
            &second_peer.to_string_lossy(),
        ],
    );
    run(&second_peer, &["config", "user.name", "Peer"]);
    run(
        &second_peer,
        &["config", "user.email", "peer@example.invalid"],
    );
    run(&second_peer, &["config", "commit.gpgsign", "false"]);
    peer_commit(&origin_peer, "from-origin.txt");
    peer_commit(&second_peer, "from-second.txt");

    env.manager.fetch(&env.workspace).unwrap();

    let tip = |peer: &Path| {
        String::from_utf8(
            std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(peer)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    assert_eq!(
        env.git(&["rev-parse", "origin/main"]).trim(),
        tip(&origin_peer).trim()
    );
    assert_eq!(
        env.git(&["rev-parse", "second/main"]).trim(),
        tip(&second_peer).trim()
    );
}

#[test]
fn pull_refuses_divergence_even_with_rebase_and_autostash_configured() {
    let env = Env::new();
    let (_, peer) = remote(&env, "origin");
    peer_commit(&peer, "remote.txt");
    env.write("local.txt", "local\n");
    env.git(&["add", "."]);
    env.git(&["commit", "-m", "local"]);
    env.write("file.txt", "dirty\n");
    for key in ["pull.rebase", "merge.autostash", "rebase.autostash"] {
        env.git(&["config", key, "true"]);
    }
    let before = env.git(&["rev-parse", "HEAD"]);
    let error = env
        .manager
        .pull(&env.workspace, true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("fast-forward"), "{error}");
    assert_eq!(env.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(env.read("file.txt"), "dirty\n");
    assert_eq!(env.git(&["stash", "list"]), "");
    assert!(!env.root.join("remote.txt").exists());
}

#[test]
fn pull_will_not_autostash_overlapping_dirty_files() {
    let env = Env::new();
    let (_, peer) = remote(&env, "origin");
    peer_commit(&peer, "file.txt");
    env.write("file.txt", "dirty\n");
    env.git(&["config", "merge.autostash", "true"]);
    let before = env.git(&["rev-parse", "HEAD"]);
    assert!(env.manager.pull(&env.workspace, true).is_err());
    assert_eq!(env.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(env.read("file.txt"), "dirty\n");
    assert_eq!(env.git(&["stash", "list"]), "");
}

#[test]
fn pull_checks_live_agents_again_and_only_confirmation_changes_files() {
    let env = Env::new();
    let (_, peer) = remote(&env, "origin");
    peer_commit(&peer, "remote.txt");
    let sub = env.subfolder_workspace();
    let session = env.start_agent(&sub.id);
    for _ in 0..2 {
        assert_eq!(
            env.manager.pull(&env.workspace, false).unwrap(),
            GuardedAction::AgentsRunning {
                agents: vec!["shell-1".into()]
            }
        );
        assert!(!env.root.join("remote.txt").exists());
        assert!(env.manager.git_operations().is_empty());
    }
    assert_eq!(
        env.manager.pull(&env.workspace, true).unwrap(),
        GuardedAction::Done
    );
    assert_eq!(env.read("remote.txt"), "from peer\n");
    env.stop(session);
}

#[test]
fn push_preserves_non_fast_forward_rejection_and_remote_history() {
    let env = Env::new();
    let (bare, peer) = remote(&env, "origin");
    peer_commit(&peer, "remote.txt");
    env.write("local.txt", "local\n");
    env.git(&["add", "."]);
    env.git(&["commit", "-m", "local"]);
    let before = run(&bare, &["rev-parse", "main"]);
    let error = env.manager.push(&env.workspace).unwrap_err().to_string();
    assert!(error.contains("rejected"), "{error}");
    assert_eq!(run(&bare, &["rev-parse", "main"]), before);
}

#[test]
fn push_selects_only_remote_or_origin_and_refuses_ambiguous_or_detached() {
    let env = Env::new();
    let error = env.manager.push(&env.workspace).unwrap_err().to_string();
    assert!(error.contains("upstream"), "{error}");
    remote(&env, "only");
    assert_eq!(env.changes().upstream.as_deref(), Some("only/main"));
    env.git(&["branch", "--unset-upstream"]);
    env.git(&["remote", "add", "second", "unused"]);
    assert!(
        env.manager
            .push(&env.workspace)
            .unwrap_err()
            .to_string()
            .contains("unambiguous")
    );
    env.git(&["remote", "rename", "only", "origin"]);
    env.manager.push(&env.workspace).unwrap();
    assert_eq!(env.changes().upstream.as_deref(), Some("origin/main"));
    env.git(&["switch", "--detach"]);
    assert!(
        env.manager
            .push(&env.workspace)
            .unwrap_err()
            .to_string()
            .contains("detached")
    );
    assert!(
        env.manager
            .pull(&env.workspace, true)
            .unwrap_err()
            .to_string()
            .contains("upstream")
    );
}

#[test]
fn network_errors_include_git_reason_and_terminal_credential_hint() {
    let env = Env::new();
    env.git(&[
        "remote",
        "add",
        "origin",
        &env.dir.join("missing.git").to_string_lossy(),
    ]);
    let error = env.manager.fetch(&env.workspace).unwrap_err().to_string();
    assert!(
        error.contains("does not appear to be a git repository"),
        "{error}"
    );
    assert!(error.contains("once in a terminal"), "{error}");
    assert!(env.manager.git_operations().is_empty());
}

fn wait_for(path: &Path) {
    let until = Instant::now() + Duration::from_secs(15);
    while !path.exists() {
        assert!(Instant::now() < until, "{} didn't appear", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn cancel_lists_the_action_kills_hook_children_and_stale_cancel_is_harmless() {
    let env = Env::new();
    remote(&env, "origin");
    env.hook(
        "pre-push",
        "touch hook-started\n(sleep 3; touch survived) &\nsleep 60",
    );
    std::thread::scope(|scope| {
        let push = scope.spawn(|| env.manager.push(&env.workspace));
        wait_for(&env.root.join("hook-started"));
        let ops = env.manager.git_operations();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].action, "Push");
        assert_eq!(ops[0].workspace_id, env.workspace);
        assert!(!ops[0].workspace_name.is_empty());
        assert!(
            env.manager
                .fetch(&env.workspace)
                .unwrap_err()
                .to_string()
                .contains("Another Git action")
        );
        let started = Instant::now();
        env.manager.cancel_git_operation(&ops[0].id).unwrap();
        assert!(
            push.join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(env.manager.git_operations().is_empty());
        std::thread::sleep(Duration::from_secs(3));
        assert!(!env.root.join("survived").exists());

        std::fs::remove_file(env.root.join("hook-started")).unwrap();
        env.hook("pre-push", "touch hook-started\nsleep 1");
        let next = scope.spawn(|| env.manager.push(&env.workspace));
        wait_for(&env.root.join("hook-started"));
        assert_ne!(env.manager.git_operations()[0].id, ops[0].id);
        env.manager.cancel_git_operation(&ops[0].id).unwrap();
        next.join().unwrap().unwrap();
    });
}

#[test]
fn staging_runs_beside_a_push() {
    let env = Env::new();
    remote(&env, "origin");
    env.hook("pre-push", "touch hook-started\nsleep 3");
    env.write("file.txt", "during push\n");
    std::thread::scope(|scope| {
        let push = scope.spawn(|| env.manager.push(&env.workspace));
        wait_for(&env.root.join("hook-started"));
        let started = Instant::now();
        env.stage(&["file.txt"]);
        env.unstage(&["file.txt"]);
        env.manager.stage_all(&env.workspace).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        // Only the push is listed: staging is quick and never shown as an operation.
        assert_eq!(env.manager.git_operations().len(), 1);
        push.join().unwrap().unwrap();
    });
    assert_eq!(env.staged("file.txt"), Some(Staged::All));
}

#[test]
fn shutdown_cancels_git_even_without_a_session_and_refuses_new_actions() {
    let env = Env::new();
    env.write("file.txt", "changed\n");
    env.stage(&["file.txt"]);
    env.hook(
        "pre-commit",
        "touch hook-started\n(sleep 3; touch survived) &\nsleep 60",
    );
    std::thread::scope(|scope| {
        let commit = scope.spawn(|| env.manager.commit(&env.workspace, "never".into()));
        wait_for(&env.root.join("hook-started"));
        let started = Instant::now();
        env.manager.shutdown();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(
            commit
                .join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
    });
    assert!(env.manager.git_operations().is_empty());
    assert!(
        env.manager
            .fetch(&env.workspace)
            .unwrap_err()
            .to_string()
            .contains("quitting")
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(!env.root.join("survived").exists());
}

/// Return one HTTP authentication challenge. No credentials or external network are involved.
fn auth_challenge() -> (String, std::thread::JoinHandle<()>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/repo.git", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(15);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < until, "Git didn't request authentication");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("{e}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let mut header = String::new();
        loop {
            let start = header.len();
            assert!(reader.read_line(&mut header).unwrap() > 0);
            assert!(header.len() < 32 * 1024);
            if &header[start..] == "\r\n" {
                break;
            }
        }
        stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    (url, server)
}

#[test]
fn missing_credentials_fail_without_a_terminal_prompt() {
    let env = Env::new();
    let (url, server) = auth_challenge();
    env.git(&["remote", "add", "origin", &url]);
    // Clear the user's helper list for this throwaway repository only.
    env.git(&["config", "credential.helper", ""]);
    env.git(&["config", "http.proxy", ""]);
    env.git(&["config", "core.askPass", ""]);
    let error = env.manager.fetch(&env.workspace).unwrap_err().to_string();
    server.join().unwrap();
    assert!(error.contains("terminal prompts disabled"), "{error}");
    assert!(error.contains("once in a terminal"), "{error}");
}

#[test]
fn cancel_stops_a_waiting_credential_helper_and_its_children() {
    let env = Env::new();
    let (url, server) = auth_challenge();
    env.git(&["remote", "add", "origin", &url]);
    env.git(&["config", "credential.helper", ""]);
    env.git(&["config", "http.proxy", ""]);
    env.git(&[
        "config",
        "--add",
        "credential.helper",
        "!f() { touch helper-started; (sleep 3; touch survived) & sleep 60; }; f",
    ]);
    std::thread::scope(|scope| {
        let fetch = scope.spawn(|| env.manager.fetch(&env.workspace));
        wait_for(&env.root.join("helper-started"));
        let operation = env.manager.git_operations().remove(0);
        assert_eq!(operation.action, "Fetch");
        env.manager.cancel_git_operation(&operation.id).unwrap();
        assert!(
            fetch
                .join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
    });
    server.join().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(!env.root.join("survived").exists());
}

#[test]
fn configured_ssh_command_is_preserved_and_can_be_cancelled() {
    let env = Env::new();
    env.git(&["remote", "add", "origin", "ssh://example.invalid/repo.git"]);
    env.git(&["config", "ssh.variant", "ssh"]);
    let shim = env.dir.join("ssh shim.sh");
    std::fs::write(
        &shim,
        "touch ssh-started\n(sleep 3; touch survived) &\nsleep 60\n",
    )
    .unwrap();
    env.git(&[
        "config",
        "core.sshCommand",
        &format!("sh '{}'", shim.to_string_lossy().replace('\\', "/")),
    ]);
    std::thread::scope(|scope| {
        let fetch = scope.spawn(|| env.manager.fetch(&env.workspace));
        wait_for(&env.root.join("ssh-started"));
        let operation = env.manager.git_operations().remove(0);
        env.manager.cancel_git_operation(&operation.id).unwrap();
        assert!(
            fetch
                .join()
                .unwrap()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
    });
    std::thread::sleep(Duration::from_secs(3));
    assert!(!env.root.join("survived").exists());
}

#[test]
fn stage_all_and_unstage_all_cover_every_kind_of_change() {
    let env = Env::new();
    env.write("file.txt", "edited\n");
    env.write("dir with space/new.txt", "new\n");
    std::fs::remove_file(env.root.join("old name.txt")).unwrap();
    env.manager.stage_all(&env.workspace).unwrap();
    let changes = env.changes();
    assert!(changes.unstaged.is_empty(), "{changes:?}");
    assert_eq!(changes.total_staged, 3);
    env.manager.unstage_all(&env.workspace).unwrap();
    let changes = env.changes();
    assert!(changes.staged.is_empty(), "{changes:?}");
    assert_eq!(env.read("file.txt"), "edited\n");
    // Nothing to do is not an error.
    env.manager.unstage_all(&env.workspace).unwrap();
}

#[test]
fn unstage_all_works_with_no_commits() {
    let env = Env::uncommitted();
    env.write("first.txt", "one\n");
    env.manager.stage_all(&env.workspace).unwrap();
    assert_eq!(env.staged("first.txt"), Some(Staged::All));
    env.manager.unstage_all(&env.workspace).unwrap();
    assert_eq!(env.staged("first.txt"), Some(Staged::None));
}

#[test]
fn stage_all_and_unstage_all_leave_conflicts_and_the_merge_alone() {
    let env = Env::new();
    env.side_branch("side", "file.txt", "side\n");
    env.write("file.txt", "main\n");
    env.git(&["add", "."]);
    env.git(&["commit", "-m", "main"]);
    assert!(Git::run_at(&env.root, &["merge", "side"]).is_err());
    env.write("unrelated.txt", "x\n");
    env.manager.stage_all(&env.workspace).unwrap();
    assert_eq!(env.staged("unrelated.txt"), Some(Staged::All));
    assert_eq!(env.changes().unstaged[0].status, "U");
    env.manager.unstage_all(&env.workspace).unwrap();
    assert_eq!(env.staged("unrelated.txt"), Some(Staged::None));
    assert_eq!(
        env.changes()
            .unstaged
            .iter()
            .find(|f| f.path == "file.txt")
            .unwrap()
            .status,
        "U"
    );
    // A bare `git reset` would have ended the merge.
    assert!(env.root.join(".git/MERGE_HEAD").exists());
}

#[test]
fn set_index_text_stages_exactly_the_text_and_checks_what_it_replaces() {
    use spindle_lib::git::changes::content_hash;
    let env = Env::new();
    env.write("file.txt", "one\ntwo\nthree\n");
    let index = content_hash(env.git(&["show", ":file.txt"]).as_bytes());
    let staged = env
        .manager
        .set_index_text(&env.workspace, "file.txt", "one\ntwo\n", Some(&index))
        .unwrap();
    assert_eq!(env.git(&["show", ":file.txt"]), "one\ntwo\n");
    assert_eq!(staged, content_hash(b"one\ntwo\n"));
    assert_eq!(env.read("file.txt"), "one\ntwo\nthree\n");
    assert_eq!(env.staged("file.txt"), Some(Staged::Some));
    // The same expectation again is stale now: nothing is written.
    let error = env
        .manager
        .set_index_text(&env.workspace, "file.txt", "other\n", Some(&index))
        .unwrap_err()
        .to_string();
    assert!(error.contains("changed since"), "{error}");
    assert_eq!(env.git(&["show", ":file.txt"]), "one\ntwo\n");
    // A following change chains on the returned hash.
    env.manager
        .set_index_text(&env.workspace, "file.txt", "one\n", Some(&staged))
        .unwrap();
    assert_eq!(env.git(&["show", ":file.txt"]), "one\n");

    // An untracked file: the index had no copy, so the expectation is `None`.
    env.write("new.txt", "a\nb\n");
    assert!(
        env.manager
            .set_index_text(&env.workspace, "new.txt", "a\n", Some(&index))
            .is_err()
    );
    env.manager
        .set_index_text(&env.workspace, "new.txt", "a\n", None)
        .unwrap();
    assert_eq!(env.git(&["show", ":new.txt"]), "a\n");
    assert!(env.manager.git_operations().is_empty());
}

#[test]
fn set_index_text_stores_what_git_add_would_with_autocrlf() {
    let env = Env::new();
    env.git(&["config", "core.autocrlf", "true"]);
    env.write("file.txt", "one\r\ntwo\r\n");
    let index = spindle_lib::git::changes::content_hash(
        &Git::run_at(&env.root, &["cat-file", "--filters", ":file.txt"]).unwrap(),
    );
    env.manager
        .set_index_text(&env.workspace, "file.txt", "one\r\ntwo\r\n", Some(&index))
        .unwrap();
    // The blob has LF, as `git add` would store it.
    assert_eq!(env.git(&["cat-file", "-p", ":file.txt"]), "one\ntwo\n");
}

#[test]
fn set_index_text_refuses_paths_outside_and_conflicts() {
    let env = Env::new();
    for path in ["../outside.txt", ".git/../../x", ""] {
        assert!(
            env.manager
                .set_index_text(&env.workspace, path, "x", None)
                .is_err(),
            "{path}"
        );
    }
    env.side_branch("side", "file.txt", "side\n");
    env.write("file.txt", "main\n");
    env.git(&["add", "."]);
    env.git(&["commit", "-m", "main"]);
    assert!(Git::run_at(&env.root, &["merge", "side"]).is_err());
    let error = env
        .manager
        .set_index_text(&env.workspace, "file.txt", "x\n", None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("conflict"), "{error}");
}

#[test]
fn write_file_saves_only_changed_files_and_checks_the_disk_copy() {
    use spindle_lib::git::changes::content_hash;
    let env = Env::new();
    env.write("file.txt", "edited\r\n");
    let loaded = content_hash(b"edited\r\n");
    let saved = env
        .manager
        .write_file(&env.workspace, "file.txt", "saved\r\n", Some(&loaded))
        .unwrap();
    assert_eq!(env.read("file.txt"), "saved\r\n");
    assert_eq!(saved, content_hash(b"saved\r\n"));
    // Something else wrote it since: refused unless told to overwrite.
    env.write("file.txt", "agent\n");
    let error = env
        .manager
        .write_file(&env.workspace, "file.txt", "mine\n", Some(&saved))
        .unwrap_err()
        .to_string();
    assert!(error.contains("changed on disk"), "{error}");
    assert_eq!(env.read("file.txt"), "agent\n");
    env.manager
        .write_file(&env.workspace, "file.txt", "mine\n", None)
        .unwrap();
    assert_eq!(env.read("file.txt"), "mine\n");
    // Untracked files count as changed.
    env.write("new.txt", "a\n");
    env.manager
        .write_file(&env.workspace, "new.txt", "b\n", None)
        .unwrap();
    // Unchanged, ignored and outside files are refused.
    env.write(".gitignore", "ignored.txt\n");
    env.write("ignored.txt", "secret\n");
    for path in [
        "old name.txt",
        "ignored.txt",
        ".git/config",
        "../outside.txt",
    ] {
        assert!(
            env.manager
                .write_file(&env.workspace, path, "x", None)
                .is_err(),
            "{path}"
        );
    }
    assert_eq!(env.read("ignored.txt"), "secret\n");
}
