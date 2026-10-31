pub mod agents;
pub mod commands;
pub mod domain;
pub mod platform;
pub mod terminal;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use agents::providers::ProviderRegistry;
use agents::{SessionEvents, SessionManager};
use domain::SessionInfo;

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
            let events = Box::new(TauriEvents(app.handle().clone()));
            app.manage(SessionManager::new(ProviderRegistry::builtin(), events));
            Ok(())
        })
        .on_page_load(|webview, payload| {
            // A (re)loading page has no live channels; it re-attaches after loading.
            if payload.event() == PageLoadEvent::Started {
                webview.state::<SessionManager>().detach_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::sessions::create_session,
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
