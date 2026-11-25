//! Saved configuration + running sessions, end to end: a real SQLite file (reopened to simulate
//! an app restart) and real processes under ConPTY / a Unix PTY.

use agent_organizer_lib::agents::configuration::{AgentUpdate, NewAgent, StartMode};
use agent_organizer_lib::agents::hierarchy::{
    NewFeature, NewProject, NewRepo, NewWorkspace, RepoUpdate, WorkspaceUpdate,
};
use agent_organizer_lib::agents::{SessionEvents, SessionManager, providers::ProviderRegistry};
use agent_organizer_lib::domain::{
    Agent, AppSettings, AppearanceSettings, Feature, NotificationSettings, ProviderId,
    ProviderSettings, SessionInfo, SessionStatus, TerminalSettings, Theme, Workspace,
    WorkspaceKind,
};
use agent_organizer_lib::storage::Store;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct NoEvents;
impl SessionEvents for NoEvents {
    fn sessions_changed(&self, _: Vec<SessionInfo>) {}
}

/// A temporary folder holding the database and any workspace folders; removed on drop.
struct Env(PathBuf);
impl Env {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ao agents {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    /// Opens the app's state from disk, like a fresh app start.
    fn start_app(&self) -> SessionManager {
        let store = Store::open(&self.0.join("agent-organizer.sqlite3")).unwrap();
        SessionManager::new(ProviderRegistry::builtin(), store, Box::new(NoEvents))
    }
    /// A path in the test folder that doesn't exist yet.
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    fn folder(&self, name: &str) -> String {
        let dir = self.0.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shell_agent(workspace_id: &str) -> NewAgent {
    NewAgent {
        name: "Test agent".into(),
        provider: ProviderId::Custom,
        workspace_id: workspace_id.into(),
        executable: Some(if cfg!(windows) { "cmd.exe" } else { "sh" }.into()),
        extra_args: if cfg!(windows) {
            vec!["/d".into(), "/q".into()]
        } else {
            vec![]
        },
        env_overrides: BTreeMap::from([("AO_TEST".into(), "value with spaces".into())]),
        organizer_mcp_enabled: false,
    }
}

/// A project rooted at `root` with its root workspace.
fn project_with_root(manager: &SessionManager, root: &str) -> (String, Workspace) {
    let project = manager
        .create_repo(NewRepo {
            name: "Project".into(),
            root_path: root.into(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    let workspace = manager
        .tree()
        .unwrap()
        .workspaces
        .into_iter()
        .find(|w| w.repo_id.as_deref() == Some(project.id.as_str()))
        .unwrap();
    (project.id, workspace)
}

/// A feature (with no repos, so no Git needed) in a new project that `repo_id` is moved into.
fn feature_for_repo(
    manager: &SessionManager,
    repo_id: &str,
    name: &str,
    folder: String,
) -> Feature {
    let project = manager
        .create_project(NewProject {
            name: format!("{name} project"),
        })
        .unwrap();
    manager
        .set_repo_project(repo_id, Some(project.id.clone()))
        .unwrap();
    manager
        .create_feature(NewFeature {
            project_id: project.id,
            name: name.into(),
            branch: "feature/x".into(),
            repo_ids: vec![],
            folder: Some(folder),
        })
        .unwrap()
        .feature
}

fn plain_workspace(
    manager: &SessionManager,
    repo_id: &str,
    feature_id: Option<&str>,
    path: &str,
) -> Workspace {
    manager
        .create_workspace(NewWorkspace {
            repo_id: repo_id.into(),
            feature_id: feature_id.map(String::from),
            name: None,
            kind: WorkspaceKind::Plain,
            path: Some(path.into()),
        })
        .unwrap()
}

fn edit(agent: &Agent) -> AgentUpdate {
    AgentUpdate {
        name: agent.name.clone(),
        executable: agent.executable.clone(),
        extra_args: agent.extra_args.clone(),
        env_overrides: agent.env_overrides.clone(),
        last_provider_session_id: agent.last_provider_session_id.clone(),
        notifications_enabled: agent.notifications_enabled,
        organizer_mcp_enabled: agent.organizer_mcp_enabled,
    }
}

fn saved_agent(manager: &SessionManager, id: &str) -> Agent {
    manager
        .tree()
        .unwrap()
        .agents
        .into_iter()
        .find(|a| a.id == id)
        .unwrap()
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

fn this_exe() -> String {
    std::env::current_exe()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn message<T: std::fmt::Debug>(result: Result<T, impl std::fmt::Display>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn shared_workspace_configuration_and_lifecycle() {
    let env = Env::new();
    let manager = env.start_app();
    let (_, root) = project_with_root(&manager, &env.folder("repo"));
    let a = manager.create_agent(shell_agent(&root.id)).unwrap();
    let b = manager.create_agent(shell_agent(&root.id)).unwrap();
    assert_ne!(a.id, b.id);
    assert!(manager.list().is_empty());
    let first = manager.start_agent(&a.id, StartMode::New).unwrap();
    let second = manager.start_agent(&b.id, StartMode::New).unwrap();
    assert_ne!(first.pid, second.pid);
    assert_eq!(first.agent_id.as_deref(), Some(a.id.as_str()));
    assert_eq!(first.cwd, root.path);
    assert!(message(manager.start_agent(&a.id, StartMode::New)).contains("already running"));
    assert!(manager.remove_agent(&a.id).is_err());
    let mut update = edit(&a);
    update.name = "Renamed".into();
    manager.update_agent(&a.id, update).unwrap();
    let title = |id| {
        manager
            .list()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .title
    };
    assert_eq!(title(first.id), "Renamed");
    manager.write(first.id, b"exit 7\r".to_vec()).unwrap();
    assert_eq!(
        wait_exit(&manager, first.id),
        SessionStatus::Exited {
            code: Some(7),
            stopped: false
        }
    );
    let restarted = manager.start_agent(&a.id, StartMode::New).unwrap();
    assert_ne!(restarted.id, first.id);
    assert_eq!(manager.list().len(), 2);
    manager.stop(restarted.id).unwrap();
    assert!(matches!(
        wait_exit(&manager, restarted.id),
        SessionStatus::Exited { stopped: true, .. }
    ));
    let status = manager
        .list()
        .into_iter()
        .find(|s| s.id == second.id)
        .unwrap()
        .status;
    assert_eq!(status, SessionStatus::Running);
    manager.remove_agent(&a.id).unwrap();
    assert_eq!(manager.tree().unwrap().agents.len(), 1);
    assert!(Path::new(&root.path).is_dir());
    manager.shutdown();
}

#[test]
fn failed_launch_preserves_config_and_override_fixes_it() {
    let env = Env::new();
    let manager = env.start_app();
    let (_, root) = project_with_root(&manager, &env.folder("repo"));
    let mut request = shell_agent(&root.id);
    request.provider = ProviderId::Codex;
    request.executable = None;
    request.extra_args = vec!["--version".into()];
    let agent = manager.create_agent(request).unwrap();
    let mut settings = AppSettings::default();
    settings.provider_paths.codex = Some("ao-no-such-provider".into());
    manager.set_settings(settings.clone()).unwrap();
    assert!(message(manager.start_agent(&agent.id, StartMode::New)).contains("not found on PATH"));
    assert!(manager.list().is_empty());
    assert_eq!(manager.tree().unwrap().agents.len(), 1);
    // Use a real executable override without invoking any model. Provider argument tests
    // cover exact flags; the platform integration suite separately covers npm shims.
    settings.provider_paths.codex = Some(this_exe());
    manager.set_settings(settings).unwrap();
    let session = manager.start_agent(&agent.id, StartMode::New).unwrap();
    assert!(matches!(
        wait_exit(&manager, session.id),
        SessionStatus::Exited { stopped: false, .. }
    ));
    manager.shutdown();
}

#[test]
fn rejects_invalid_names_environment_and_settings() {
    let env = Env::new();
    let manager = env.start_app();
    let (_, root) = project_with_root(&manager, &env.folder("repo"));
    let mut r = shell_agent(&root.id);
    r.name = " ".into();
    assert!(manager.create_agent(r).is_err());
    let mut r = shell_agent(&root.id);
    r.env_overrides.insert("bad=name".into(), "x".into());
    assert!(manager.create_agent(r).is_err());
    let mut r = shell_agent(&root.id);
    r.executable = Some("  ".into());
    assert!(manager.create_agent(r).is_err());
    assert!(
        manager
            .create_agent(shell_agent("no-such-workspace"))
            .is_err()
    );
    assert!(manager.tree().unwrap().agents.is_empty());

    let mut settings = AppSettings::default();
    settings.terminal.font_size = 2;
    assert!(manager.set_settings(settings.clone()).is_err());
    settings.terminal = TerminalSettings {
        font_family: "   ".into(),
        font_size: 12,
    };
    assert!(manager.set_settings(settings).is_err());
    assert_eq!(manager.settings().unwrap(), AppSettings::default());
}

#[test]
fn simultaneous_start_requests_launch_only_once() {
    let env = Env::new();
    let manager = env.start_app();
    let (_, root) = project_with_root(&manager, &env.folder("repo"));
    let agent = manager.create_agent(shell_agent(&root.id)).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let manager = manager.clone();
            let id = agent.id.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                manager.start_agent(&id, StartMode::New)
            })
        })
        .collect();
    let successes = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(Result::is_ok)
        .count();
    assert_eq!(successes, 1);
    assert_eq!(manager.list().len(), 1);
    manager.shutdown();
}

#[test]
fn everything_reappears_after_restart() {
    let env = Env::new();
    let root_dir = env.folder("repo with spaces");
    let other_dir = env.folder("scratch ü");
    let (tree, settings) = {
        let manager = env.start_app();
        let (project_id, root) = project_with_root(&manager, &root_dir);
        let feature = feature_for_repo(&manager, &project_id, "Login flow", env.path("login flow"));
        let plain = plain_workspace(&manager, &project_id, Some(&feature.id), &other_dir);
        manager
            .create_repo(NewRepo {
                name: "Second".into(),
                root_path: other_dir.clone(),
                add_root_workspace: false,
                project_id: None,
            })
            .unwrap();
        let mut claude = shell_agent(&root.id);
        claude.name = "Claude".into();
        claude.provider = ProviderId::ClaudeCode;
        claude.executable = None;
        claude.extra_args = vec!["--model".into(), "two words".into()];
        let claude = manager.create_agent(claude).unwrap();
        let mut update = edit(&claude);
        update.last_provider_session_id = Some("0B0F4BB2-8A5E-4F3E-9D4B-1C2D3E4F5A6B".into());
        manager.update_agent(&claude.id, update).unwrap();
        let plain_agent = manager.create_agent(shell_agent(&plain.id)).unwrap();
        let settings = AppSettings {
            worktree_location: None,
            feature_location: None,
            provider_paths: ProviderSettings {
                claude_code: Some(r"C:\Tools\claude.exe".into()),
                codex: None,
                cursor: None,
            },
            terminal: TerminalSettings {
                font_family: "Consolas".into(),
                font_size: 16,
            },
            notifications: NotificationSettings {
                enabled: false,
                bell: true,
                quiet_seconds: 45,
            },
            appearance: AppearanceSettings {
                theme: Theme::Light,
            },
        };
        manager.set_settings(settings.clone()).unwrap();
        // A failed start (the configured path doesn't exist) changes no saved data.
        assert!(manager.start_agent(&claude.id, StartMode::New).is_err());
        // A running session is not configuration and leaves nothing behind.
        manager
            .start_agent(&plain_agent.id, StartMode::New)
            .unwrap();
        let tree = manager.tree().unwrap();
        manager.shutdown();
        (tree, settings)
    };
    assert_eq!(tree.projects.len(), 1);
    assert_eq!(tree.repos.len(), 2);
    assert_eq!(tree.features.len(), 1);
    // The root, the plain folder and the feature's folder.
    assert_eq!(tree.workspaces.len(), 3);
    assert_eq!(tree.agents.len(), 2);

    let manager = env.start_app();
    let reopened = manager.tree().unwrap();
    assert!(manager.list().is_empty(), "every agent starts stopped");
    assert_eq!(manager.settings().unwrap(), settings);
    assert_eq!(reopened, tree);
    let claude = reopened.agents.iter().find(|a| a.name == "Claude").unwrap();
    assert_eq!(
        claude.last_provider_session_id.as_deref(),
        Some("0b0f4bb2-8a5e-4f3e-9d4b-1c2d3e4f5a6b")
    );
    assert_eq!(claude.extra_args, ["--model", "two words"]);
}

#[test]
fn resume_uses_the_saved_session_id_across_restarts() {
    let env = Env::new();
    let root_dir = env.folder("repo");
    let paths = AppSettings {
        provider_paths: ProviderSettings {
            claude_code: Some(this_exe()),
            codex: Some(this_exe()),
            cursor: None,
        },
        ..AppSettings::default()
    };
    let (claude_id, codex_id, custom_id, assigned) = {
        let manager = env.start_app();
        manager.set_settings(paths).unwrap();
        let (_, root) = project_with_root(&manager, &root_dir);
        let mut request = shell_agent(&root.id);
        request.executable = None;
        request.extra_args = vec![];
        request.provider = ProviderId::ClaudeCode;
        let claude = manager.create_agent(request).unwrap();
        let mut request = shell_agent(&root.id);
        request.executable = None;
        request.extra_args = vec![];
        request.provider = ProviderId::Codex;
        let codex = manager.create_agent(request).unwrap();
        let custom = manager.create_agent(shell_agent(&root.id)).unwrap();

        assert!(
            message(manager.start_agent(&claude.id, StartMode::Resume))
                .contains("no saved session")
        );
        let fresh = manager.start_agent(&claude.id, StartMode::New).unwrap();
        assert_eq!(fresh.args[0], "--session-id");
        let assigned = fresh.args[1].clone();
        assert_eq!(
            fresh.provider_session_id.as_deref(),
            Some(assigned.as_str())
        );
        wait_exit(&manager, fresh.id);
        manager.shutdown();
        (claude.id, codex.id, custom.id, assigned)
    };

    let manager = env.start_app();
    assert_eq!(
        saved_agent(&manager, &claude_id).last_provider_session_id,
        Some(assigned.clone())
    );
    let resumed = manager.start_agent(&claude_id, StartMode::Resume).unwrap();
    assert_eq!(resumed.args[..2], ["--resume", assigned.as_str()]);
    wait_exit(&manager, resumed.id);
    assert_eq!(
        saved_agent(&manager, &claude_id).last_provider_session_id,
        Some(assigned.clone())
    );

    // Codex: no automatic capture; an entered ID enables Resume; New replaces it.
    let codex = saved_agent(&manager, &codex_id);
    assert_eq!(codex.last_provider_session_id, None);
    assert!(
        message(manager.start_agent(&codex_id, StartMode::Resume)).contains("no saved session")
    );
    let mut update = edit(&codex);
    update.last_provider_session_id = Some("not-a-uuid".into());
    assert!(message(manager.update_agent(&codex_id, update)).contains("UUID"));
    let entered = uuid::Uuid::new_v4().to_string();
    let mut update = edit(&codex);
    update.last_provider_session_id = Some(format!(" {entered} "));
    manager.update_agent(&codex_id, update).unwrap();
    let resumed = manager.start_agent(&codex_id, StartMode::Resume).unwrap();
    assert_eq!(
        resumed.args[..3],
        ["--no-daemon", "resume", entered.as_str()]
    );
    wait_exit(&manager, resumed.id);
    let fresh = manager.start_agent(&codex_id, StartMode::New).unwrap();
    assert_eq!(fresh.args, ["--no-daemon"]);
    wait_exit(&manager, fresh.id);
    assert_eq!(
        saved_agent(&manager, &codex_id).last_provider_session_id,
        None
    );

    // Custom commands can't resume at all.
    let custom = saved_agent(&manager, &custom_id);
    let mut update = edit(&custom);
    update.last_provider_session_id = Some(entered);
    assert!(message(manager.update_agent(&custom_id, update)).contains("can't resume"));
    manager.shutdown();
}

#[test]
fn missing_workspace_is_flagged_and_cannot_start_until_fixed() {
    let env = Env::new();
    let root_dir = env.folder("repo");
    let doomed = env.folder("doomed");
    let (workspace_id, agent_id) = {
        let manager = env.start_app();
        let (project_id, _) = project_with_root(&manager, &root_dir);
        let workspace = plain_workspace(&manager, &project_id, None, &doomed);
        let agent = manager.create_agent(shell_agent(&workspace.id)).unwrap();
        (workspace.id, agent.id)
    };
    // Deleted while the app was closed.
    std::fs::remove_dir_all(&doomed).unwrap();

    let manager = env.start_app();
    let tree = manager.tree().unwrap();
    let flags: Vec<_> = tree
        .workspaces
        .iter()
        .map(|w| (w.kind, w.missing))
        .collect();
    assert_eq!(
        flags,
        [(WorkspaceKind::Main, false), (WorkspaceKind::Plain, true)]
    );
    assert_eq!(
        tree.agents.len(),
        1,
        "agents of a missing workspace are kept"
    );
    let err = message(manager.start_agent(&agent_id, StartMode::New));
    assert!(err.contains("is missing"), "{err}");
    assert!(manager.list().is_empty());

    // Fix 1: restore the folder.
    std::fs::create_dir_all(&doomed).unwrap();
    assert!(!manager.tree().unwrap().workspaces[1].missing);
    std::fs::remove_dir_all(&doomed).unwrap();

    // Fix 2: point the workspace at another folder. Keeping the missing path is allowed
    // for a rename; pointing at a folder that doesn't exist is not.
    let rename = |path: &str| WorkspaceUpdate {
        name: "relocated".into(),
        feature_id: None,
        path: path.into(),
    };
    let renamed = manager
        .update_workspace(&workspace_id, rename(&doomed))
        .unwrap();
    assert!(renamed.missing);
    let nowhere = env.0.join("nowhere").to_string_lossy().into_owned();
    assert!(
        manager
            .update_workspace(&workspace_id, rename(&nowhere))
            .is_err()
    );
    let moved = env.folder("moved");
    let fixed = manager
        .update_workspace(&workspace_id, rename(&moved))
        .unwrap();
    assert!(!fixed.missing);
    assert!(!manager.tree().unwrap().workspaces[1].missing);
    let session = manager.start_agent(&agent_id, StartMode::New).unwrap();
    assert_eq!(session.cwd, fixed.path);
    manager.shutdown();
}

#[test]
fn deleting_refuses_running_agents_and_never_touches_disk() {
    let env = Env::new();
    let manager = env.start_app();
    let root_dir = env.folder("repo");
    let other_dir = env.folder("other");
    let keep = Path::new(&other_dir).join("keep.txt");
    std::fs::write(&keep, "user data").unwrap();
    let (project_id, root) = project_with_root(&manager, &root_dir);
    let feature = feature_for_repo(&manager, &project_id, "F", env.path("f"));
    let plain = plain_workspace(&manager, &project_id, Some(&feature.id), &other_dir);
    let running = manager.create_agent(shell_agent(&plain.id)).unwrap();
    let idle = manager.create_agent(shell_agent(&root.id)).unwrap();
    let session = manager.start_agent(&running.id, StartMode::New).unwrap();

    assert!(message(manager.delete_workspace(&plain.id)).contains("Stop"));
    assert!(message(manager.delete_repo(&project_id)).contains("Stop"));
    // A feature only groups; deleting it leaves the workspace (and its running agent) alone.
    manager.delete_feature(&feature.id).unwrap();
    let tree = manager.tree().unwrap();
    assert!(tree.features.is_empty());
    let ungrouped = tree.workspaces.iter().find(|w| w.id == plain.id).unwrap();
    assert_eq!(ungrouped.feature_id, None);
    assert_eq!(manager.list()[0].status, SessionStatus::Running);
    // A workspace without running agents can go even while another one runs.
    manager.delete_workspace(&root.id).unwrap();
    assert!(
        manager
            .tree()
            .unwrap()
            .agents
            .iter()
            .all(|a| a.id != idle.id)
    );

    manager.stop(session.id).unwrap();
    wait_exit(&manager, session.id);
    manager.delete_workspace(&plain.id).unwrap();
    assert!(
        manager.list().is_empty(),
        "the finished terminal goes with its agent"
    );
    manager.delete_repo(&project_id).unwrap();
    let tree = manager.tree().unwrap();
    let project = tree.projects[0].id.clone();
    assert!(tree.repos.is_empty() && tree.workspaces.is_empty() && tree.agents.is_empty());
    // The project only groups; deleting it never touched a repo.
    manager.delete_project(&project).unwrap();
    assert_eq!(manager.tree().unwrap(), Default::default());
    assert!(Path::new(&root_dir).is_dir());
    assert_eq!(std::fs::read_to_string(&keep).unwrap(), "user data");
    manager.shutdown();
}

#[test]
fn hierarchy_rules() {
    let env = Env::new();
    let manager = env.start_app();
    let root_dir = env.folder("repo");
    let (project_id, root) = project_with_root(&manager, &root_dir);
    let new_root = |repo_id: &str| NewWorkspace {
        repo_id: repo_id.into(),
        feature_id: None,
        name: None,
        kind: WorkspaceKind::Main,
        path: None,
    };
    assert!(
        message(manager.create_workspace(new_root(&project_id))).contains("already has a root")
    );
    let plain = |path: &str| NewWorkspace {
        kind: WorkspaceKind::Plain,
        path: Some(path.into()),
        ..new_root(&project_id)
    };
    assert!(
        message(manager.create_workspace(plain(&root_dir))).contains("already has a workspace")
    );
    assert!(manager.create_workspace(plain("relative")).is_err());
    let worktree = NewWorkspace {
        kind: WorkspaceKind::Worktree,
        ..plain(&env.folder("wt"))
    };
    assert!(manager.create_workspace(worktree).is_err());

    // Features belong to one project.
    let other = manager
        .create_repo(NewRepo {
            name: "Other".into(),
            root_path: env.folder("other"),
            add_root_workspace: false,
            project_id: None,
        })
        .unwrap();
    let foreign = feature_for_repo(&manager, &other.id, "Foreign", env.path("foreign"));
    let mut grouped = plain(&env.folder("x"));
    grouped.feature_id = Some(foreign.id.clone());
    assert!(manager.create_workspace(grouped).is_err());
    // The root workspace can be added later, named "root", and follows the project root.
    let added = manager.create_workspace(new_root(&other.id)).unwrap();
    assert_eq!(added.name, "root");
    assert!(
        manager
            .update_workspace(
                &added.id,
                WorkspaceUpdate {
                    name: "root".into(),
                    feature_id: None,
                    path: env.folder("elsewhere"),
                }
            )
            .is_err()
    );
    let moved_root = env.folder("moved root");
    let renamed = manager
        .update_repo(
            &project_id,
            RepoUpdate {
                name: "Renamed".into(),
                root_path: moved_root.clone(),
                default_branch: Some(" develop ".into()),
            },
        )
        .unwrap();
    assert_eq!(renamed.default_branch.as_deref(), Some("develop"));
    let tree = manager.tree().unwrap();
    let root_now = tree.workspaces.iter().find(|w| w.id == root.id).unwrap();
    assert_eq!(root_now.path, renamed.root_path);
    assert!(root_now.path.ends_with("moved root"));
    assert!(tree.repos.iter().any(|p| p.name == "Renamed"));

    // Moving the root is refused while an agent runs there; renaming is fine.
    let agent = manager.create_agent(shell_agent(&root.id)).unwrap();
    let session = manager.start_agent(&agent.id, StartMode::New).unwrap();
    let back = |name: &str, path: &str| RepoUpdate {
        name: name.into(),
        root_path: path.into(),
        default_branch: Some("  ".into()),
    };
    assert!(message(manager.update_repo(&project_id, back("Again", &root_dir))).contains("Stop"));
    let again = manager
        .update_repo(&project_id, back("Again", &root_now.path))
        .unwrap();
    assert_eq!(again.default_branch, None);
    manager.stop(session.id).unwrap();
    wait_exit(&manager, session.id);
    manager.shutdown();
}
