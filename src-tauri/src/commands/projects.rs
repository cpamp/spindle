use super::user_error;
use crate::agents::SessionManager;
use crate::agents::hierarchy::{
    NewFeature, NewProject, NewWorkspace, ProjectUpdate, WorkspaceUpdate,
};
use crate::domain::{Feature, Project, Tree, Workspace};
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
pub async fn update_project(
    manager: State<'_, SessionManager>,
    id: String,
    update: ProjectUpdate,
) -> CommandResult<Project> {
    manager.update_project(&id, update).map_err(user_error)
}
#[tauri::command]
pub async fn delete_project(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_project(&id).map_err(user_error)
}
#[tauri::command]
pub async fn create_feature(
    manager: State<'_, SessionManager>,
    request: NewFeature,
) -> CommandResult<Feature> {
    manager.create_feature(request).map_err(user_error)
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
pub async fn open_workspace_folder(
    manager: State<'_, SessionManager>,
    id: String,
) -> CommandResult<()> {
    manager.open_workspace_folder(&id).map_err(user_error)
}
#[tauri::command]
pub async fn delete_workspace(manager: State<'_, SessionManager>, id: String) -> CommandResult<()> {
    manager.delete_workspace(&id).map_err(user_error)
}
