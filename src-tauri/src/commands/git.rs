use super::user_error;
use crate::agents::SessionManager;
use crate::agents::worktrees::{
    ImportWorktree, NewWorktree, RemovalPreview, RemovalResult, RemoveWorktree,
};
use crate::domain::Workspace;
use crate::git::{Repository, Status};
use tauri::State;

// Git and filesystem work runs on the blocking pool; it never blocks the UI or async executor.
macro_rules! git_command {
    ($name:ident ($($arg:ident : $ty:ty),*) -> $result:ty, |$m:ident| $body:expr) => {
        #[tauri::command]
        pub async fn $name(manager: State<'_, SessionManager>, $($arg: $ty),*) -> Result<$result, String> {
            let $m = manager.inner().clone();
            tauri::async_runtime::spawn_blocking(move || $body.map_err(user_error)).await.map_err(user_error)?
        }
    };
}
git_command!(project_git(id: String) -> Option<Repository>, |m| m
    .project_git(&id));
git_command!(workspace_git(id: String) -> Option<Status>, |m| m
    .workspace_git(&id));
git_command!(create_worktree(request: NewWorktree) -> Workspace, |m| m
    .create_worktree(request));
git_command!(import_worktree(request: ImportWorktree) -> Workspace, |m| m
    .import_worktree(request));
git_command!(
    preview_worktree_removal(id: String) -> RemovalPreview,
    |m| m.preview_worktree_removal(&id)
);
git_command!(
    remove_worktree(request: RemoveWorktree) -> RemovalResult,
    |m| m.remove_worktree(request)
);
git_command!(
    prune_worktrees(project_id: String, expected_paths: Vec<String>) -> (),
    |m| m.prune_worktrees(&project_id, expected_paths)
);
