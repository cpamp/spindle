use super::user_error;
use crate::agents::SessionManager;
use crate::agents::hierarchy::{NewProject, NewRepo, NewWorkspace, RepoUpdate, WorkspaceUpdate};
use crate::domain::{Project, Repo, Tree, Workspace};
use crate::platform::shell_window::ShellWindow;
use tauri::State;

type CommandResult<T> = Result<T, String>;

/// Every saved record, with missing workspaces flagged.
#[tauri::command]
pub async fn get_tree(manager: State<'_, SessionManager>) -> CommandResult<Tree> {
    manager.tree().map_err(user_error)
}
#[tauri::command]
pub async fn create_project(
    manager: State<'_, SessionManager>,
    request: NewProject,
) -> CommandResult<Project> {
    manager.create_project(request).map_err(user_error)
}
#[tauri::command]
pub async fn rename_project(
    manager: State<'_, SessionManager>,
    id: String,
    name: String,
) -> CommandResult<()> {
    manager.rename_project(&id, &name).map_err(user_error)
}
#[tauri::command]
pub async fn delete_project(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_project(&id).map_err(user_error)
}
#[tauri::command]
pub async fn create_repo(
    manager: State<'_, SessionManager>,
    request: NewRepo,
) -> CommandResult<Repo> {
    manager.create_repo(request).map_err(user_error)
}
#[tauri::command]
pub async fn update_repo(
    manager: State<'_, SessionManager>,
    id: String,
    update: RepoUpdate,
) -> CommandResult<Repo> {
    manager.update_repo(&id, update).map_err(user_error)
}
#[tauri::command]
pub async fn set_repo_project(
    manager: State<'_, SessionManager>,
    id: String,
    project_id: Option<String>,
) -> CommandResult<()> {
    manager
        .set_repo_project(&id, project_id)
        .map_err(user_error)
}
#[tauri::command]
pub async fn delete_repo(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_repo(&id).map_err(user_error)
}
/// Where a new feature's folder goes by default.
#[tauri::command]
pub async fn feature_base(manager: State<'_, SessionManager>) -> CommandResult<String> {
    manager
        .feature_base()
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(user_error)
}
#[tauri::command]
pub async fn rename_feature(
    manager: State<'_, SessionManager>,
    id: String,
    name: String,
) -> CommandResult<()> {
    manager.rename_feature(&id, &name).map_err(user_error)
}
#[tauri::command]
pub async fn delete_feature(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_feature(&id).map_err(user_error)
}
#[tauri::command]
pub async fn create_workspace(
    manager: State<'_, SessionManager>,
    request: NewWorkspace,
) -> CommandResult<Workspace> {
    manager.create_workspace(request).map_err(user_error)
}
#[tauri::command]
pub async fn update_workspace(
    manager: State<'_, SessionManager>,
    id: String,
    update: WorkspaceUpdate,
) -> CommandResult<Workspace> {
    manager.update_workspace(&id, update).map_err(user_error)
}
#[tauri::command]
pub async fn set_workspace_feature(
    manager: State<'_, SessionManager>,
    id: String,
    feature_id: Option<String>,
) -> CommandResult<Workspace> {
    manager
        .set_workspace_feature(&id, feature_id)
        .map_err(user_error)
}
#[tauri::command]
pub async fn open_workspace_folder(
    manager: State<'_, SessionManager>,
    id: String,
) -> CommandResult<()> {
    manager.open_workspace_folder(&id).map_err(user_error)
}
#[tauri::command]
pub async fn open_workspace_shell(
    manager: State<'_, SessionManager>,
    id: String,
    kind: ShellWindow,
) -> CommandResult<()> {
    manager.open_workspace_shell(&id, kind).map_err(user_error)
}
#[tauri::command]
pub async fn open_repo_folder(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.open_repo_folder(&id).map_err(user_error)
}
#[tauri::command]
pub async fn open_repo_shell(
    manager: State<'_, SessionManager>,
    id: String,
    kind: ShellWindow,
) -> CommandResult<()> {
    manager.open_repo_shell(&id, kind).map_err(user_error)
}
#[tauri::command]
pub async fn delete_workspace(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_workspace(&id).map_err(user_error)
}
