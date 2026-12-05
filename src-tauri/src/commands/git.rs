use super::user_error;
use crate::agents::SessionManager;
use crate::agents::hierarchy::{FeatureCreated, NewFeature};
use crate::agents::worktrees::{
    BranchChoice, GitOperation, GuardedAction, ImportWorktree, NewWorktree, RemovalPreview,
    RemovalResult, RemoveWorktree,
};
use crate::domain::Workspace;
use crate::git::changes::{FilePatch, FileSides, Side, WorkspaceChanges};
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
git_command!(repo_git(id: String) -> Option<Repository>, |m| m
    .repo_git(&id));
// Features create worktrees, so they run Git; each repo's failure comes back as a warning.
git_command!(create_feature(request: NewFeature) -> FeatureCreated, |m| m
    .create_feature(request));
git_command!(
    add_repo_to_feature(feature_id: String, repo_id: String) -> Workspace,
    |m| m.add_repo_to_feature(&feature_id, &repo_id)
);
git_command!(workspace_git(id: String) -> Option<Status>, |m| m
    .workspace_git(&id));
git_command!(
    workspace_changes(id: String) -> Option<WorkspaceChanges>,
    |m| m.workspace_changes(&id)
);
git_command!(
    file_patch(id: String, path: String, original_path: Option<String>, side: Side) -> FilePatch,
    |m| m.file_patch(&id, &path, original_path.as_deref(), side)
);
git_command!(
    file_sides(id: String, path: String, original_path: Option<String>, side: Side) -> FileSides,
    |m| m.file_sides(&id, &path, original_path.as_deref(), side)
);
git_command!(workspace_branches(id: String) -> Vec<BranchChoice>, |m| m
    .workspace_branches(&id));
git_command!(stage_paths(id: String, paths: Vec<String>) -> (), |m| m
    .stage_paths(&id, paths));
git_command!(unstage_paths(id: String, paths: Vec<String>) -> (), |m| m
    .unstage_paths(&id, paths));
git_command!(stage_all(id: String) -> (), |m| m.stage_all(&id));
git_command!(unstage_all(id: String) -> (), |m| m.unstage_all(&id));
git_command!(
    set_index_text(id: String, path: String, text: String, expected: Option<String>) -> String,
    |m| m.set_index_text(&id, &path, &text, expected.as_deref())
);
git_command!(
    write_file(id: String, path: String, text: String, expected: Option<String>) -> String,
    |m| m.write_file(&id, &path, &text, expected.as_deref())
);
git_command!(commit(id: String, message: String) -> String, |m| m
    .commit(&id, message));
git_command!(
    switch_branch(id: String, branch: String, confirm_running: bool) -> GuardedAction,
    |m| m.switch_branch(&id, &branch, confirm_running)
);
git_command!(create_branch(id: String, branch: String) -> (), |m| m
    .create_branch(&id, &branch));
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
    prune_worktrees(repo_id: String, expected_paths: Vec<String>) -> (),
    |m| m.prune_worktrees(&repo_id, expected_paths)
);

git_command!(fetch(id: String) -> (), |m| m.fetch(&id));
git_command!(
    pull(id: String, confirm_running: bool) -> GuardedAction,
    |m| m.pull(&id, confirm_running)
);
git_command!(push(id: String) -> (), |m| m.push(&id));
git_command!(cancel_git_operation(id: String) -> (), |m| m
    .cancel_git_operation(&id));
#[tauri::command]
pub fn git_operations(manager: State<'_, SessionManager>) -> Vec<GitOperation> {
    manager.git_operations()
}
