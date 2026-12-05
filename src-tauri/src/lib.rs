pub mod agents;
pub mod commands;
pub mod domain;
pub mod git;
pub mod notifications;
pub mod organizer;
pub mod platform;
pub mod storage;
pub mod terminal;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use agents::providers::ProviderRegistry;
use agents::{SessionEvents, SessionManager};
use domain::SessionInfo;
use notifications::Notification;
use storage::Store;

/// Overrides the data folder, e.g. to run a test instance without touching real settings.
const DATA_DIR_VAR: &str = "SPINDLE_DATA_DIR";
const DATABASE_FILE: &str = "spindle.sqlite3";
/// Holds provider hook configuration files (decisions D36).
const ATTENTION_DIR: &str = "attention";
/// Holds provider MCP configuration for Organizer MCP (no credentials).
const ORGANIZER_DIR: &str = "organizer";
const MAIN_WINDOW: &str = "main";

/// The app was called "Agent Organizer" before; its data folder and database had these names.
const LEGACY_IDENTIFIER: &str = "dev.agent-organizer.app";
const LEGACY_DATABASE_FILE: &str = "agent-organizer.sqlite3";

/// Moves the data folder from before the rename to Spindle, once, if there's no new one yet.
/// Failure is logged and the app starts with a fresh folder.
fn migrate_legacy_data_dir(dir: &std::path::Path) {
    let Some(legacy) = dir.parent().map(|p| p.join(LEGACY_IDENTIFIER)) else {
        return;
    };
    if dir.exists() || !legacy.is_dir() {
        return;
    }
    if let Err(e) = std::fs::rename(&legacy, dir) {
        tracing::warn!(error = %e, from = %legacy.display(), "moving the old data folder failed");
        return;
    }
    for suffix in ["", "-wal", "-shm"] {
        let old = dir.join(format!("{LEGACY_DATABASE_FILE}{suffix}"));
        if old.exists() {
            let new = dir.join(format!("{DATABASE_FILE}{suffix}"));
            if let Err(e) = std::fs::rename(&old, &new) {
                tracing::warn!(error = %e, file = %old.display(), "renaming the old database failed");
            }
        }
    }
    tracing::info!(from = %legacy.display(), to = %dir.display(), "moved the old data folder");
}

/// Forwards session list changes to the frontend.
struct TauriEvents(AppHandle);

impl SessionEvents for TauriEvents {
    fn sessions_changed(&self, sessions: Vec<SessionInfo>) {
        if let Err(e) = self.0.emit("sessions-changed", sessions) {
            tracing::warn!(error = %e, "emitting sessions-changed failed");
        }
    }

    fn agent_session_changed(&self) {
        if let Err(e) = self.0.emit("agent-session-changed", ()) {
            tracing::warn!(error = %e, "emitting agent-session-changed failed");
        }
    }

    fn workspace_changed(&self, workspace_id: String) {
        if let Err(e) = self.0.emit("workspace-changed", workspace_id) {
            tracing::warn!(error = %e, "emitting workspace-changed failed");
        }
    }

    fn tree_changed(&self) {
        if let Err(e) = self.0.emit("tree-changed", ()) {
            tracing::warn!(error = %e, "emitting tree-changed failed");
        }
    }

    fn git_operations_changed(&self) {
        if let Err(e) = self.0.emit("git-operations-changed", ()) {
            tracing::warn!(error = %e, "emitting git-operations-changed failed");
        }
    }

    fn notify(&self, notification: Notification) {
        let app = self.0.clone();
        let agent_id = notification.agent_id.clone();
        let shown = notifications::toast::show(
            &self.0.config().identifier,
            &notification.title,
            &notification.body,
            move || activate_agent(&app, &agent_id),
        );
        if let Err(e) = shown {
            tracing::warn!(error = %e, "showing a notification failed");
        }
    }
}

/// A notification was clicked: bring the window forward and let the page select the agent.
fn activate_agent(app: &AppHandle, agent_id: &str) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    if let Err(e) = app.emit("attention-activate", agent_id) {
        tracing::warn!(error = %e, "emitting attention-activate failed");
    }
}

/// A panic on a worker thread or inside a command must not vanish silently; it is logged with
/// its location. Sessions and commands are isolated, so the rest of the app keeps running.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "internal error");
        default(info);
    }));
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    log_panics();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = match std::env::var_os(DATA_DIR_VAR) {
                Some(dir) => dir.into(),
                None => {
                    let dir = app.path().app_data_dir()?;
                    migrate_legacy_data_dir(&dir);
                    dir
                }
            };
            let path = dir.join(DATABASE_FILE);
            tracing::info!(path = %path.display(), "opening settings database");
            let store = Store::open(&path)
                .map_err(|e| format!("{e}\nDatabase file: {}", path.display()))?;
            let events = Box::new(TauriEvents(app.handle().clone()));
            let manager = SessionManager::new(ProviderRegistry::builtin(), store, events);
            // Without hooks, agents still get the fallback signals (D38).
            if let Err(e) = std::env::current_exe()
                .and_then(|exe| manager.enable_attention_hooks(exe, dir.join(ATTENTION_DIR)))
            {
                tracing::warn!(error = %e, "attention hooks unavailable");
            }
            // Without it, agents with Organizer MCP enabled launch without it (shown as such).
            if let Err(e) = std::env::current_exe()
                .and_then(|exe| manager.enable_organizer(exe, dir.join(ORGANIZER_DIR)))
            {
                tracing::warn!(error = %e, "Organizer MCP unavailable");
            }
            let tree = manager.tree()?;
            tracing::info!(
                projects = tree.projects.len(),
                repos = tree.repos.len(),
                workspaces = tree.workspaces.len(),
                missing = tree.workspaces.iter().filter(|w| w.missing).count(),
                agents = tree.agents.len(),
                "reconciled saved configuration; all agents stopped"
            );
            app.manage(manager);
            Ok(())
        })
        .on_page_load(|webview, payload| {
            // A (re)loading page has no live channels; it re-attaches after loading.
            if payload.event() == PageLoadEvent::Started {
                webview.state::<SessionManager>().detach_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::agents::list_providers,
            commands::agents::create_agent,
            commands::agents::update_agent,
            commands::agents::start_agent,
            commands::agents::remove_agent,
            commands::agents::get_settings,
            commands::agents::set_settings,
            commands::agents::get_platform_info,
            commands::git::repo_git,
            commands::git::create_feature,
            commands::git::add_repo_to_feature,
            commands::git::workspace_git,
            commands::git::workspace_changes,
            commands::git::file_patch,
            commands::git::file_sides,
            commands::git::workspace_branches,
            commands::git::stage_paths,
            commands::git::unstage_paths,
            commands::git::stage_all,
            commands::git::unstage_all,
            commands::git::set_index_text,
            commands::git::write_file,
            commands::git::commit,
            commands::git::switch_branch,
            commands::git::create_branch,
            commands::git::fetch,
            commands::git::pull,
            commands::git::push,
            commands::git::git_operations,
            commands::git::cancel_git_operation,
            commands::git::create_worktree,
            commands::git::import_worktree,
            commands::git::preview_worktree_removal,
            commands::git::remove_worktree,
            commands::git::prune_worktrees,
            commands::projects::get_tree,
            commands::projects::create_project,
            commands::projects::rename_project,
            commands::projects::delete_project,
            commands::projects::create_repo,
            commands::projects::update_repo,
            commands::projects::set_repo_project,
            commands::projects::delete_repo,
            commands::projects::feature_base,
            commands::projects::rename_feature,
            commands::projects::delete_feature,
            commands::projects::create_workspace,
            commands::projects::update_workspace,
            commands::projects::set_workspace_feature,
            commands::projects::delete_workspace,
            commands::projects::open_workspace_folder,
            commands::projects::open_workspace_shell,
            commands::projects::open_repo_folder,
            commands::projects::open_repo_shell,
            commands::sessions::list_sessions,
            commands::sessions::attach_session,
            commands::sessions::detach_session,
            commands::sessions::ack_output,
            commands::sessions::write_input,
            commands::sessions::write_input_bytes,
            commands::sessions::resize_session,
            commands::sessions::stop_session,
            commands::sessions::close_session,
            commands::sessions::set_attention_focus,
            commands::sessions::quit_app,
        ])
        .build(tauri::generate_context!());
    // Setup failures (e.g. an unreadable database, decisions D24) end here. Release builds have
    // no console, so tell the user instead of panicking into the void.
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            platform::dialog::show_fatal_error("Spindle couldn't start", &e.to_string());
            std::process::exit(1);
        }
    };

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<SessionManager>().shutdown();
        }
    });
}
