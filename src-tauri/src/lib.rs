pub mod agents;
pub mod commands;
pub mod domain;
pub mod platform;
pub mod storage;
pub mod terminal;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use agents::providers::ProviderRegistry;
use agents::{SessionEvents, SessionManager};
use domain::SessionInfo;
use storage::Store;

/// Overrides the data folder, e.g. to run a test instance without touching real settings.
const DATA_DIR_VAR: &str = "AGENT_ORGANIZER_DATA_DIR";
const DATABASE_FILE: &str = "agent-organizer.sqlite3";

/// Forwards session list changes to the frontend.
struct TauriEvents(AppHandle);

impl SessionEvents for TauriEvents {
    fn sessions_changed(&self, sessions: Vec<SessionInfo>) {
        if let Err(e) = self.0.emit("sessions-changed", sessions) {
            tracing::warn!(error = %e, "emitting sessions-changed failed");
        }
    }
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let app = tauri::Builder::default()
        .setup(|app| {
            let dir = match std::env::var_os(DATA_DIR_VAR) {
                Some(dir) => dir.into(),
                None => app.path().app_data_dir()?,
            };
            let path = dir.join(DATABASE_FILE);
            tracing::info!(path = %path.display(), "opening settings database");
            let store = Store::open(&path)?;
            let events = Box::new(TauriEvents(app.handle().clone()));
            let manager = SessionManager::new(ProviderRegistry::builtin(), store, events);
            let tree = manager.tree()?;
            tracing::info!(
                projects = tree.projects.len(),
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
            commands::projects::get_tree,
            commands::projects::create_project,
            commands::projects::update_project,
            commands::projects::delete_project,
            commands::projects::create_feature,
            commands::projects::rename_feature,
            commands::projects::delete_feature,
            commands::projects::create_workspace,
            commands::projects::update_workspace,
            commands::projects::delete_workspace,
            commands::sessions::list_sessions,
            commands::sessions::attach_session,
            commands::sessions::detach_session,
            commands::sessions::ack_output,
            commands::sessions::write_input,
            commands::sessions::write_input_bytes,
            commands::sessions::resize_session,
            commands::sessions::stop_session,
            commands::sessions::close_session,
            commands::sessions::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build the Tauri application");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<SessionManager>().shutdown();
        }
    });
}
