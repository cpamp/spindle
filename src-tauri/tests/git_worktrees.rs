//! Real repositories, filesystem changes, SQLite and PTY sessions. Git setup uses the same
//! argument-array process boundary as production. No network, credentials or provider accounts.
use agent_organizer_lib::agents::configuration::{NewAgent, StartMode};
use agent_organizer_lib::agents::hierarchy::{NewFeature, NewProject, NewRepo, NewWorkspace};
use agent_organizer_lib::agents::worktrees::{ImportWorktree, NewWorktree, RemoveWorktree};
use agent_organizer_lib::agents::{SessionEvents, SessionManager, providers::ProviderRegistry};
use agent_organizer_lib::domain::{
    ProviderId, SessionInfo, SessionStatus, Workspace, WorkspaceKind,
};
use agent_organizer_lib::git::Git;
use agent_organizer_lib::storage::Store;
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
}
impl Env {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ao git spaces {}", uuid::Uuid::new_v4()));
        let root = dir.join("my repo");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "--initial-branch=main"]);
        run(&root, &["config", "user.name", "Test"]);
        run(&root, &["config", "user.email", "test@example.invalid"]);
        run(&root, &["config", "commit.gpgsign", "false"]);
        run(&root, &["config", "core.autocrlf", "false"]);
        std::fs::write(root.join("tracked file.txt"), "initial\n").unwrap();
        std::fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
        run(&root, &["add", "."]);
        run(&root, &["commit", "-m", "initial"]);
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
        Self {
            dir,
            root,
            manager,
            project,
        }
    }
    fn create(&self, branch: &str, new_branch: bool) -> Workspace {
        self.manager
            .create_worktree(NewWorktree {
                repo_id: self.project.clone(),
                feature_id: None,
                name: None,
                branch: branch.into(),
                new_branch,
                base_branch: None,
                path: None,
            })
            .unwrap()
    }
    fn remove_request(&self, workspace: &Workspace) -> RemoveWorktree {
        RemoveWorktree {
            preview: self
                .manager
                .preview_worktree_removal(&workspace.id)
                .unwrap(),
            confirm_changes: false,
            delete_branch: false,
            confirm_unmerged_branch: false,
        }
    }
    fn shell(&self, workspace: &Workspace) -> String {
        self.manager
            .create_agent(NewAgent {
                name: "Shell".into(),
                provider: ProviderId::Custom,
                workspace_id: workspace.id.clone(),
                executable: Some(if cfg!(windows) { "cmd.exe" } else { "sh" }.into()),
                extra_args: if cfg!(windows) {
                    vec!["/d".into(), "/q".into()]
                } else {
                    vec![]
                },
                env_overrides: BTreeMap::new(),
                organizer_mcp_enabled: false,
            })
            .unwrap()
            .id
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn wait_exit(manager: &SessionManager, id: u64) -> SessionStatus {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let status = manager
            .list()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .status;
        if matches!(status, SessionStatus::Exited { .. }) {
            return status;
        }
        assert!(Instant::now() < until, "session did not exit");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A second committed repository next to the first.
fn second_repo(env: &Env, name: &str) -> PathBuf {
    let root = env.dir.join(name);
    std::fs::create_dir_all(&root).unwrap();
    run(&root, &["init", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "Test"]);
    run(&root, &["config", "user.email", "test@example.invalid"]);
    run(&root, &["config", "commit.gpgsign", "false"]);
    std::fs::write(root.join("b.txt"), "b\n").unwrap();
    run(&root, &["add", "."]);
    run(&root, &["commit", "-m", "initial"]);
    root
}

#[test]
fn a_feature_spans_repos_in_one_folder() {
    let env = Env::new();
    let other_root = second_repo(&env, "other repo");
    let other = env
        .manager
        .create_repo(NewRepo {
            name: "Other".into(),
            root_path: other_root.to_string_lossy().into(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    let project = env
        .manager
        .create_project(NewProject {
            name: "Acme".into(),
        })
        .unwrap();
    // Only repos of the project can join its features.
    let request = |repo_ids: Vec<String>| NewFeature {
        project_id: project.id.clone(),
        name: "Checkout redesign".into(),
        branch: "feature/checkout".into(),
        repo_ids,
        folder: Some(
            env.dir
                .join("features")
                .join("checkout")
                .to_string_lossy()
                .into(),
        ),
    };
    assert!(
        env.manager
            .create_feature(request(vec![env.project.clone()]))
            .is_err()
    );
    for repo in [&env.project, &other.id] {
        env.manager
            .set_repo_project(repo, Some(project.id.clone()))
            .unwrap();
    }
    // The branch already exists in one repo and is new in the other.
    run(&other_root, &["branch", "feature/checkout"]);
    let created = env
        .manager
        .create_feature(request(vec![env.project.clone(), other.id.clone()]))
        .unwrap();
    assert!(created.warnings.is_empty(), "{:?}", created.warnings);
    let feature = created.feature;
    let tree = env.manager.tree().unwrap();
    let members: Vec<_> = tree
        .workspaces
        .iter()
        .filter(|w| w.feature_id.as_deref() == Some(&*feature.id))
        .collect();
    assert_eq!(members.len(), 3);
    let folder = members
        .iter()
        .find(|w| w.kind == WorkspaceKind::Feature)
        .unwrap();
    assert_eq!(folder.repo_id, None);
    assert_eq!(folder.path, feature.folder);
    for worktree in members.iter().filter(|w| w.kind == WorkspaceKind::Worktree) {
        assert!(Path::new(&worktree.path).starts_with(&feature.folder));
        assert_eq!(worktree.branch.as_deref(), Some("feature/checkout"));
        assert_eq!(
            run(Path::new(&worktree.path), &["branch", "--show-current"]).trim(),
            "feature/checkout"
        );
    }
    // Adding a repo again is refused; a repo leaving the project leaves the feature too.
    assert!(
        env.manager
            .add_repo_to_feature(&feature.id, &other.id)
            .is_err()
    );
    env.manager.set_repo_project(&other.id, None).unwrap();
    let tree = env.manager.tree().unwrap();
    assert_eq!(
        tree.workspaces
            .iter()
            .filter(|w| w.feature_id.as_deref() == Some(&*feature.id))
            .count(),
        2
    );
    // Back in the project, its saved worktree on the branch rejoins instead of a new one.
    env.manager
        .set_repo_project(&other.id, Some(project.id.clone()))
        .unwrap();
    let rejoined = env
        .manager
        .add_repo_to_feature(&feature.id, &other.id)
        .unwrap();
    assert!(Path::new(&rejoined.path).starts_with(&feature.folder));
    assert_eq!(env.manager.tree().unwrap().workspaces.len(), 5);

    // An agent in the feature folder keeps the feature from being deleted.
    let folder_workspace = env
        .manager
        .tree()
        .unwrap()
        .workspaces
        .into_iter()
        .find(|w| w.kind == WorkspaceKind::Feature)
        .unwrap();
    assert!(env.manager.delete_workspace(&folder_workspace.id).is_err());
    let agent = env.shell(&folder_workspace);
    let session = env.manager.start_agent(&agent, StartMode::New).unwrap();
    assert!(env.manager.delete_feature(&feature.id).is_err());
    env.manager.stop(session.id).unwrap();
    wait_exit(&env.manager, session.id);
    env.manager.delete_feature(&feature.id).unwrap();
    let tree = env.manager.tree().unwrap();
    assert!(tree.features.is_empty());
    assert!(tree.agents.is_empty());
    // The worktrees stay, ungrouped under their repos, and nothing on disk is deleted.
    assert_eq!(tree.workspaces.len(), 4);
    assert!(tree.workspaces.iter().all(|w| w.feature_id.is_none()));
    assert!(Path::new(&feature.folder).is_dir());
    env.manager.shutdown();
}

fn run(path: &Path, args: &[&str]) -> String {
    String::from_utf8(Git::run_at(path, args).unwrap()).unwrap()
}

#[test]
fn create_new_and_existing_list_import_and_persist_with_spaces_and_slashes() {
    let env = Env::new();
    let project = env
        .manager
        .create_project(NewProject {
            name: "Acme".into(),
        })
        .unwrap();
    env.manager
        .set_repo_project(&env.project, Some(project.id.clone()))
        .unwrap();
    let feature = env
        .manager
        .create_feature(NewFeature {
            project_id: project.id,
            name: "Feature".into(),
            branch: "feature/unused".into(),
            repo_ids: vec![],
            folder: Some(env.dir.join("feature folder").to_string_lossy().into()),
        })
        .unwrap()
        .feature;
    let workspace = env
        .manager
        .create_worktree(NewWorktree {
            repo_id: env.project.clone(),
            feature_id: Some(feature.id.clone()),
            name: Some("Slash branch".into()),
            branch: "feature/new".into(),
            new_branch: true,
            base_branch: None,
            path: Some(
                env.dir
                    .join("explicit worktree with spaces")
                    .to_string_lossy()
                    .into(),
            ),
        })
        .unwrap();
    assert_eq!(workspace.feature_id, Some(feature.id));
    assert!(
        Path::new(&workspace.path)
            .join("tracked file.txt")
            .is_file()
    );
    run(&env.root, &["branch", "feature/existing"]);
    let existing = env.create("feature/existing", false);
    assert_eq!(existing.branch.as_deref(), Some("feature/existing"));
    assert!(existing.path.contains("my repo.worktrees"));
    let repo = env.manager.repo_git(&env.project).unwrap().unwrap();
    assert_eq!(repo.worktrees.len(), 3);
    assert!(repo.branches.contains(&"feature/new".into()));
    env.manager.delete_workspace(&existing.id).unwrap();
    assert!(Path::new(&existing.path).exists());
    let imported = env
        .manager
        .import_worktree(ImportWorktree {
            repo_id: env.project.clone(),
            feature_id: None,
            path: existing.path.clone(),
            name: None,
        })
        .unwrap();
    assert_eq!(imported.branch, existing.branch);
    assert!(
        env.manager
            .import_worktree(ImportWorktree {
                repo_id: env.project.clone(),
                feature_id: None,
                path: existing.path,
                name: None
            })
            .is_err()
    );
    let restarted = SessionManager::new(
        ProviderRegistry::builtin(),
        Store::open(&env.dir.join("state.sqlite3")).unwrap(),
        Box::new(NoEvents),
    );
    assert_eq!(env.manager.tree().unwrap(), restarted.tree().unwrap());
}

#[test]
fn selected_starting_branch_controls_new_worktree_and_project_default() {
    let env = Env::new();
    let base = env.create("feature/base", true);
    let base_path = Path::new(&base.path);
    std::fs::write(base_path.join("base-only.txt"), "from selected branch\n").unwrap();
    run(base_path, &["add", "."]);
    run(base_path, &["commit", "-m", "base branch commit"]);

    let repo = env.manager.repo_git(&env.project).unwrap().unwrap();
    assert_eq!(repo.current_branch.as_deref(), Some("main"));
    let workspace = env
        .manager
        .create_worktree(NewWorktree {
            repo_id: env.project.clone(),
            feature_id: None,
            name: None,
            branch: "feature/from-base".into(),
            new_branch: true,
            base_branch: Some("feature/base".into()),
            path: None,
        })
        .unwrap();
    assert_eq!(
        run(Path::new(&workspace.path), &["rev-parse", "HEAD"]),
        run(base_path, &["rev-parse", "HEAD"])
    );
    assert!(Path::new(&workspace.path).join("base-only.txt").is_file());
    assert!(!env.root.join("base-only.txt").exists());

    let linked_project = env
        .manager
        .create_repo(NewRepo {
            name: "Linked project".into(),
            root_path: base.path.clone(),
            add_root_workspace: false,
            project_id: None,
        })
        .unwrap();
    assert_eq!(
        env.manager
            .repo_git(&linked_project.id)
            .unwrap()
            .unwrap()
            .current_branch
            .as_deref(),
        Some("feature/base")
    );
    run(base_path, &["checkout", "--detach"]);
    assert_eq!(
        env.manager
            .repo_git(&linked_project.id)
            .unwrap()
            .unwrap()
            .current_branch,
        None
    );

    for base_branch in ["missing", "--bad", "HEAD"] {
        assert!(
            env.manager
                .create_worktree(NewWorktree {
                    repo_id: env.project.clone(),
                    feature_id: None,
                    name: None,
                    branch: "feature/invalid-base".into(),
                    new_branch: true,
                    base_branch: Some(base_branch.into()),
                    path: None,
                })
                .is_err()
        );
    }
    assert!(
        !env.manager
            .repo_git(&env.project)
            .unwrap()
            .unwrap()
            .branches
            .contains(&"feature/invalid-base".into())
    );
}

#[test]
fn status_parses_real_renames_untracked_ahead_behind_and_detached() {
    let env = Env::new();
    let w = env.create("status/branch", true);
    let path = Path::new(&w.path);
    run(path, &["branch", "--set-upstream-to=main"]);
    std::fs::write(path.join("committed"), "branch\n").unwrap();
    run(path, &["add", "."]);
    run(path, &["commit", "-m", "branch"]);
    std::fs::write(env.root.join("main-only"), "main\n").unwrap();
    run(&env.root, &["add", "."]);
    run(&env.root, &["commit", "-m", "main"]);
    run(path, &["mv", "tracked file.txt", "renamed file.txt"]);
    std::fs::write(path.join("untracked ü file.txt"), "x").unwrap();
    std::fs::write(path.join("committed"), "changed\n").unwrap();
    let status = env.manager.workspace_git(&w.id).unwrap().unwrap();
    assert_eq!((status.ahead, status.behind), (Some(1), Some(1)));
    assert!(
        status
            .files
            .iter()
            .any(|f| f.original_path.as_deref() == Some("tracked file.txt")
                && f.path == "renamed file.txt")
    );
    assert!(
        status
            .files
            .iter()
            .any(|f| f.status == "?" && f.path == "untracked ü file.txt")
    );
    assert!(status.files.iter().any(|f| f.status == ".M"));
    run(path, &["checkout", "--detach"]);
    assert_eq!(
        env.manager.workspace_git(&w.id).unwrap().unwrap().branch,
        None
    );
}

#[test]
fn dirty_removal_requires_confirmation_including_ignored_and_rechecks_preview() {
    let env = Env::new();
    let w = env.create("dirty/tree", true);
    let path = Path::new(&w.path);
    let old = env.remove_request(&w);
    std::fs::write(path.join("tracked file.txt"), "changed\n").unwrap();
    std::fs::write(path.join("untracked.txt"), "valuable\n").unwrap();
    std::fs::create_dir(path.join("ignored")).unwrap();
    std::fs::write(path.join("ignored/cache"), "ignored but valuable\n").unwrap();
    assert!(
        env.manager
            .remove_worktree(old)
            .unwrap_err()
            .to_string()
            .contains("changed since review")
    );
    let request = env.remove_request(&w);
    assert!(request.preview.status.files.iter().any(|f| f.status == "!"));
    assert!(
        env.manager
            .remove_worktree(request)
            .unwrap_err()
            .to_string()
            .contains("Explicitly confirm")
    );
    assert!(path.join("untracked.txt").is_file());
    let agent = env.shell(&w);
    let mut request = env.remove_request(&w);
    request.confirm_changes = true;
    env.manager.remove_worktree(request).unwrap();
    assert!(!path.exists());
    let tree = env.manager.tree().unwrap();
    assert!(!tree.workspaces.iter().any(|v| v.id == w.id));
    assert!(!tree.agents.iter().any(|v| v.id == agent));
    assert!(
        env.manager
            .repo_git(&env.project)
            .unwrap()
            .unwrap()
            .branches
            .contains(&"dirty/tree".into())
    );
}

#[test]
fn running_agent_in_same_folder_under_another_project_blocks_removal() {
    let env = Env::new();
    let w = env.create("running/agent", true);
    let request = env.remove_request(&w);
    let second = env
        .manager
        .create_repo(NewRepo {
            name: "Alias".into(),
            root_path: w.path.clone(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    let alias = env
        .manager
        .tree()
        .unwrap()
        .workspaces
        .into_iter()
        .find(|v| v.repo_id.as_deref() == Some(second.id.as_str()))
        .unwrap();
    let agent = env.shell(&alias);
    let session = env.manager.start_agent(&agent, StartMode::New).unwrap();
    assert!(
        env.manager
            .remove_worktree(request)
            .unwrap_err()
            .to_string()
            .contains("running agents")
    );
    assert!(Path::new(&w.path).exists());
    env.manager
        .write(session.id, b"echo from-agent>agent-output.txt\r".to_vec())
        .unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    while !Path::new(&w.path).join("agent-output.txt").exists() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(
        env.manager
            .workspace_git(&w.id)
            .unwrap()
            .unwrap()
            .files
            .iter()
            .any(|f| f.path == "agent-output.txt")
    );
    env.manager.stop(session.id).unwrap();
    while env
        .manager
        .list()
        .iter()
        .any(|s| !matches!(s.status, SessionStatus::Exited { .. }))
    {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut request = env.remove_request(&w);
    request.confirm_changes = true;
    env.manager.remove_worktree(request).unwrap();
}

#[test]
fn externally_deleted_worktree_is_detected_and_pruned_only_on_request() {
    let env = Env::new();
    let w = env.create("external/deletion", true);
    std::fs::remove_dir_all(&w.path).unwrap();
    assert!(
        env.manager
            .tree()
            .unwrap()
            .workspaces
            .iter()
            .any(|v| v.id == w.id && v.missing)
    );
    let repo = env.manager.repo_git(&env.project).unwrap().unwrap();
    let missing: Vec<_> = repo
        .worktrees
        .iter()
        .filter(|w| w.missing)
        .map(|w| w.path.clone())
        .collect();
    assert_eq!(missing.len(), 1);
    assert!(
        env.manager
            .preview_worktree_removal(&w.id)
            .unwrap_err()
            .to_string()
            .contains("prune")
    );
    assert_eq!(
        env.manager
            .repo_git(&env.project)
            .unwrap()
            .unwrap()
            .worktrees
            .len(),
        2
    );
    assert!(env.manager.prune_worktrees(&env.project, vec![]).is_err());
    env.manager.prune_worktrees(&env.project, missing).unwrap();
    assert_eq!(
        env.manager
            .repo_git(&env.project)
            .unwrap()
            .unwrap()
            .worktrees
            .len(),
        1
    );
    assert!(
        env.manager
            .tree()
            .unwrap()
            .workspaces
            .iter()
            .any(|v| v.id == w.id && v.missing)
    );
}

#[test]
fn branch_deletion_keeps_unmerged_by_default_and_requires_separate_force_consent() {
    let env = Env::new();
    let w = env.create("unmerged/kept", true);
    run(
        Path::new(&w.path),
        &["commit", "--allow-empty", "-m", "unmerged"],
    );
    let mut request = env.remove_request(&w);
    request.delete_branch = true;
    let result = env.manager.remove_worktree(request).unwrap();
    assert!(result.warning.unwrap().contains("branch kept"));
    assert!(!Path::new(&w.path).exists());
    let w = env.create("unmerged/kept", false);
    let mut request = env.remove_request(&w);
    request.delete_branch = true;
    request.confirm_unmerged_branch = true;
    assert!(
        env.manager
            .remove_worktree(request)
            .unwrap()
            .warning
            .is_none()
    );
    assert!(
        !env.manager
            .repo_git(&env.project)
            .unwrap()
            .unwrap()
            .branches
            .contains(&"unmerged/kept".into())
    );
    let w = env.create("merged/delete", true);
    let mut request = env.remove_request(&w);
    request.delete_branch = true;
    assert!(
        env.manager
            .remove_worktree(request)
            .unwrap()
            .warning
            .is_none()
    );
}

#[test]
fn protects_main_locked_invalid_branches_and_existing_directories_and_nonrepos() {
    let env = Env::new();
    let w = env.create("locked/tree", true);
    run(&env.root, &["worktree", "lock", &w.path]);
    assert!(
        env.manager
            .preview_worktree_removal(&w.id)
            .unwrap_err()
            .to_string()
            .contains("locked")
    );
    let main = env
        .manager
        .tree()
        .unwrap()
        .workspaces
        .into_iter()
        .find(|w| w.kind == WorkspaceKind::Main)
        .unwrap();
    assert!(env.manager.preview_worktree_removal(&main.id).is_err());
    for branch in ["bad name", "--force", "@{-1}", "HEAD", "main"] {
        assert!(
            env.manager
                .create_worktree(NewWorktree {
                    repo_id: env.project.clone(),
                    feature_id: None,
                    name: None,
                    branch: branch.into(),
                    new_branch: true,
                    base_branch: None,
                    path: None
                })
                .is_err()
        );
    }
    assert!(
        env.manager
            .create_worktree(NewWorktree {
                repo_id: env.project.clone(),
                feature_id: None,
                name: None,
                branch: "existing/destination".into(),
                new_branch: true,
                base_branch: None,
                path: Some(env.root.to_string_lossy().into())
            })
            .is_err()
    );
    assert!(env.root.join("tracked file.txt").exists());
    let project = env
        .manager
        .create_repo(NewRepo {
            name: "Nonrepo".into(),
            root_path: env.dir.to_string_lossy().into(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    assert!(env.manager.repo_git(&project.id).unwrap().is_none());
    assert!(
        env.manager
            .create_workspace(NewWorkspace {
                repo_id: env.project.clone(),
                feature_id: None,
                name: None,
                kind: WorkspaceKind::Worktree,
                path: Some(w.path)
            })
            .is_err()
    );
}

#[test]
fn configured_location_collision_and_ignored_only_removal() {
    let env = Env::new();
    let mut settings = env.manager.settings().unwrap();
    settings.worktree_location = Some(
        env.dir
            .join("custom base with spaces")
            .to_string_lossy()
            .into(),
    );
    env.manager.set_settings(settings.clone()).unwrap();
    let w = env.create("a/b", true);
    assert!(
        w.path
            .starts_with(settings.worktree_location.as_ref().unwrap())
    );
    assert!(
        env.manager
            .create_worktree(NewWorktree {
                repo_id: env.project.clone(),
                feature_id: None,
                name: None,
                branch: "a-b".into(),
                new_branch: true,
                base_branch: None,
                path: None
            })
            .is_err()
    );
    std::fs::create_dir(Path::new(&w.path).join("ignored")).unwrap();
    std::fs::write(Path::new(&w.path).join("ignored/file"), "keep").unwrap();
    assert!(
        env.manager
            .workspace_git(&w.id)
            .unwrap()
            .unwrap()
            .files
            .is_empty()
    );
    let request = env.remove_request(&w);
    assert!(env.manager.remove_worktree(request).is_err());
    assert!(Path::new(&w.path).join("ignored/file").exists());
}
