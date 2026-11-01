use super::user_error;
use crate::agents::SessionManager;
use crate::agents::configuration::{AgentUpdate, NewAgent, StartMode};
use crate::domain::{Agent, AppSettings, ProviderInfo, SessionInfo};
use crate::platform::info::PlatformInfo;
use tauri::State;

#[tauri::command]
pub async fn list_providers(
    manager: State<'_, SessionManager>,
) -> Result<Vec<ProviderInfo>, String> {
    Ok(manager.providers())
}
#[tauri::command]
pub async fn create_agent(
    manager: State<'_, SessionManager>,
    request: NewAgent,
) -> Result<Agent, String> {
    manager.create_agent(request).map_err(user_error)
}
#[tauri::command]
pub async fn update_agent(
    manager: State<'_, SessionManager>,
    id: String,
    update: AgentUpdate,
) -> Result<Agent, String> {
    manager.update_agent(&id, update).map_err(user_error)
}
#[tauri::command]
pub async fn start_agent(
    manager: State<'_, SessionManager>,
    id: String,
    mode: StartMode,
) -> Result<SessionInfo, String> {
    let manager = manager.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.start_agent(&id, mode))
        .await
        .map_err(user_error)?
        .map_err(user_error)
}
#[tauri::command]
pub async fn remove_agent(manager: State<'_, SessionManager>, id: String) -> Result<(), String> {
    manager.remove_agent(&id).map_err(user_error)
}
#[tauri::command]
pub async fn get_settings(manager: State<'_, SessionManager>) -> Result<AppSettings, String> {
    manager.settings().map_err(user_error)
}
#[tauri::command]
pub async fn set_settings(
    manager: State<'_, SessionManager>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    manager.set_settings(settings).map_err(user_error)
}
#[tauri::command]
pub async fn get_platform_info() -> Result<PlatformInfo, String> {
    Ok(crate::platform::info::platform_info())
}
