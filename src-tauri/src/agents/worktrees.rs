//! Coordinates Git side effects with saved configuration and the agent-start lifecycle lock.
use super::configuration::{invalid, is_live, name};
use super::hierarchy::existing_dir;
use super::session_manager::lock;
use super::{SessionError, SessionManager};
use crate::domain::{SessionInfo, Workspace, WorkspaceKind};
use crate::git::changes::{FilePatch, FileSides, WorkspaceChanges};
use crate::git::{self, Git, Repository, Status, Worktree};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorktree {
    pub project_id: String,
    pub feature_id: Option<String>,
    pub name: Option<String>,
    pub branch: String,
    pub new_branch: bool,
    pub base_branch: Option<String>,
    /// Full destination override; absent uses the configured base folder + branch slug.
    pub path: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportWorktree {
    pub project_id: String,
    pub feature_id: Option<String>,
    pub path: String,
    pub name: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPreview {
    pub workspace_id: String,
    pub worktree: Worktree,
    pub status: Status,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveWorktree {
    pub preview: RemovalPreview,
    pub confirm_changes: bool,
    pub delete_branch: bool,
    pub confirm_unmerged_branch: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalResult {
    /// Worktree removal succeeded even if optional branch deletion was refused.
    pub warning: Option<String>,
}

/// What a branch would mean for a workspace, for the branch menu.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BranchChoice {
    pub name: String,
    pub current: bool,
    /// The workspace, or else the folder, that has it checked out instead of this one.
    pub checked_out_in: Option<String>,
}
/// An action that changes files under running agents asks first, and this is the question.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GuardedAction {
    Done,
    AgentsRunning { agents: Vec<String> },
}

/// Stable operation IDs keep a late Cancel from stopping the next action in this work tree.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitOperation {
    pub id: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub path: String,
    pub action: String,
}

pub(super) struct RunningGit {
    pub info: GitOperation,
    pub cancellation: Arc<AtomicBool>,
}

/// Marks a work tree busy until dropped.
struct GitBusy<'a> {
    manager: &'a SessionManager,
    tree: PathBuf,
    workspace_id: String,
    cancellation: Arc<AtomicBool>,
}
impl Drop for GitBusy<'_> {
    fn drop(&mut self) {
        lock(&self.manager.inner.git_busy).remove(&self.tree);
        self.manager.inner.events.git_operations_changed();
        self.manager
            .inner
            .events
            .workspace_changed(self.workspace_id.clone());
    }
}

impl SessionManager {
    fn project_repo(&self, id: &str) -> Result<Git, SessionError> {
        let project = self.project(id)?;
        Git::detect(Path::new(&project.root_path))?
            .ok_or_else(|| invalid("This project is not a Git repository."))
    }
    pub fn project_git(&self, id: &str) -> Result<Option<Repository>, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let project = self.project(id)?;
        if !Path::new(&project.root_path).is_dir() {
            return Err(invalid(
                "The project folder is missing. Restore it or edit the project root.",
            ));
        }
        let Some(repo) = Git::detect(Path::new(&project.root_path))? else {
            return Ok(None);
        };
        let default_location = self
            .inner
            .store
            .settings()?
            .worktree_location
            .unwrap_or(repo.default_location()?.to_string_lossy().into_owned());
        Ok(Some(Repository {
            branches: repo.branches()?,
            current_branch: repo.current_branch()?,
            worktrees: repo.worktrees()?,
            default_location,
        }))
    }
    fn workspace_repo(&self, id: &str) -> Result<Option<Git>, SessionError> {
        let workspace = self.workspace(id)?;
        if !Path::new(&workspace.path).is_dir() {
            return Err(invalid(
                "The workspace folder is missing. Restore it, or review stale worktree registrations below.",
            ));
        }
        Ok(Git::detect(Path::new(&workspace.path))?)
    }
    pub fn workspace_git(&self, id: &str) -> Result<Option<Status>, SessionError> {
        // On Windows even a read-only Git child can hold its cwd open. Serialize reads with
        // removal so our own status refresh cannot make worktree removal fail with EBUSY.
        let _lifecycle = lock(&self.inner.lifecycle);
        Ok(self
            .workspace_repo(id)?
            .map(|repo| repo.status(false))
            .transpose()?)
    }
    pub fn workspace_changes(&self, id: &str) -> Result<Option<WorkspaceChanges>, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        Ok(self
            .workspace_repo(id)?
            .map(|repo| repo.at_toplevel()?.changes())
            .transpose()?)
    }
    fn workspace_toplevel(&self, id: &str) -> Result<Git, SessionError> {
        let repo = self
            .workspace_repo(id)?
            .ok_or_else(|| invalid("This workspace is not a Git repository."))?;
        Ok(repo.at_toplevel()?)
    }
    pub fn file_patch(
        &self,
        id: &str,
        path: &str,
        original_path: Option<&str>,
    ) -> Result<FilePatch, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        Ok(self
            .workspace_toplevel(id)?
            .file_patch(path, original_path)?)
    }
    pub fn file_sides(
        &self,
        id: &str,
        path: &str,
        original_path: Option<&str>,
    ) -> Result<FileSides, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        Ok(self
            .workspace_toplevel(id)?
            .file_sides(path, original_path)?)
    }
    pub fn workspace_branches(&self, id: &str) -> Result<Vec<BranchChoice>, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let repo = self.workspace_toplevel(id)?;
        let here = repo.root().to_string_lossy();
        let worktrees = repo.worktrees()?;
        let saved = self
            .inner
            .store
            .workspaces_in_project(&self.workspace(id)?.project_id)?;
        Ok(repo
            .branches()?
            .into_iter()
            .map(|name| {
                let holder = worktrees
                    .iter()
                    .find(|w| w.branch.as_deref() == Some(name.as_str()));
                let current = holder.is_some_and(|w| git::same_path(&w.path, &here));
                let checked_out_in = holder.filter(|_| !current).map(|w| {
                    saved
                        .iter()
                        .find(|s| git::same_path(&s.path, &w.path))
                        .map_or_else(|| w.path.clone(), |s| s.name.clone())
                });
                BranchChoice {
                    name,
                    current,
                    checked_out_in,
                }
            })
            .collect())
    }
    /// Call with `lifecycle` held, so a removal can't start between its check and this. Keyed by
    /// work tree, because a subfolder workspace or an alias under another project shares one.
    fn hold_git_busy(
        &self,
        repo: &Git,
        id: &str,
        action: &str,
    ) -> Result<GitBusy<'_>, SessionError> {
        let tree = repo.root().canonicalize().map_err(git::GitError::from)?;
        if self.inner.shutting_down.load(Ordering::SeqCst) {
            return Err(invalid("The app is quitting."));
        }
        let workspace = self.workspace(id)?;
        let cancellation = Arc::new(AtomicBool::new(false));
        {
            let mut running = lock(&self.inner.git_busy);
            if running.contains_key(&tree) {
                return Err(invalid("Another Git action is running here."));
            }
            running.insert(
                tree.clone(),
                RunningGit {
                    info: GitOperation {
                        id: uuid::Uuid::new_v4().to_string(),
                        workspace_id: id.into(),
                        workspace_name: workspace.name,
                        path: repo.root().to_string_lossy().into(),
                        action: action.into(),
                    },
                    cancellation: cancellation.clone(),
                },
            );
        }
        self.inner.events.git_operations_changed();
        Ok(GitBusy {
            manager: self,
            tree,
            workspace_id: id.into(),
            cancellation,
        })
    }

    pub fn git_operations(&self) -> Vec<GitOperation> {
        let mut operations: Vec<_> = lock(&self.inner.git_busy)
            .values()
            .map(|op| op.info.clone())
            .collect();
        operations.sort_by(|a, b| a.id.cmp(&b.id));
        operations
    }

    pub fn cancel_git_operation(&self, id: &str) -> Result<(), SessionError> {
        // Cancelling a finished operation is harmless, even if another action started since.
        if let Some(operation) = lock(&self.inner.git_busy)
            .values()
            .find(|op| op.info.id == id)
        {
            operation.cancellation.store(true, Ordering::SeqCst);
        }
        Ok(())
    }

    /// Every Git write runs like this: one at a time per work tree, with a timeout, and without
    /// the lifecycle lock. Hooks and filters can take minutes, and agent starts need that lock.
    fn git_action<T>(
        &self,
        id: &str,
        label: &str,
        action: impl FnOnce(&Git) -> Result<T, git::GitError>,
    ) -> Result<T, SessionError> {
        let (repo, _busy) = {
            let _lifecycle = lock(&self.inner.lifecycle);
            let repo = self.workspace_toplevel(id)?;
            let busy = self.hold_git_busy(&repo, id, label)?;
            (repo.cancellable(busy.cancellation.clone()), busy)
        };
        Ok(action(&repo)?)
    }
    pub fn stage_paths(&self, id: &str, paths: Vec<String>) -> Result<(), SessionError> {
        self.git_action(id, "Stage", |repo| repo.stage(&paths))
    }
    pub fn unstage_paths(&self, id: &str, paths: Vec<String>) -> Result<(), SessionError> {
        self.git_action(id, "Unstage", |repo| repo.unstage(&paths))
    }
    /// Returns Git's one-line summary of the new commit.
    pub fn commit(&self, id: &str, message: String) -> Result<String, SessionError> {
        self.git_action(id, "Commit", |repo| repo.commit(&message))
    }
    pub fn create_branch(&self, id: &str, branch: &str) -> Result<(), SessionError> {
        self.git_action(id, "Create branch", |repo| repo.create_branch(branch))?;
        self.save_branch(id, branch)
    }
    pub fn switch_branch(
        &self,
        id: &str,
        branch: &str,
        confirm_running: bool,
    ) -> Result<GuardedAction, SessionError> {
        let (repo, busy) = {
            let _lifecycle = lock(&self.inner.lifecycle);
            let repo = self.workspace_toplevel(id)?;
            let busy = self.hold_git_busy(&repo, id, "Switch branch")?;
            // Asked again on every request, so an agent started since the answer still counts.
            let agents = self.agents_using(&repo.root().to_string_lossy())?;
            if !agents.is_empty() && !confirm_running {
                return Ok(GuardedAction::AgentsRunning { agents });
            }
            (repo.cancellable(busy.cancellation.clone()), busy)
        };
        repo.switch_branch(branch)?;
        drop(busy);
        self.save_branch(id, branch)?;
        Ok(GuardedAction::Done)
    }
    pub fn fetch(&self, id: &str) -> Result<(), SessionError> {
        self.git_action(id, "Fetch", Git::fetch)
    }

    pub fn push(&self, id: &str) -> Result<(), SessionError> {
        self.git_action(id, "Push", Git::push)
    }

    pub fn pull(&self, id: &str, confirm_running: bool) -> Result<GuardedAction, SessionError> {
        let (repo, _busy) = {
            let _lifecycle = lock(&self.inner.lifecycle);
            let repo = self.workspace_toplevel(id)?;
            let busy = self.hold_git_busy(&repo, id, "Pull")?;
            let agents = self.agents_using(&repo.root().to_string_lossy())?;
            if !agents.is_empty() && !confirm_running {
                return Ok(GuardedAction::AgentsRunning { agents });
            }
            (repo.cancellable(busy.cancellation.clone()), busy)
        };
        repo.pull()?;
        Ok(GuardedAction::Done)
    }

    fn save_branch(&self, id: &str, branch: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut workspace = self.workspace(id)?;
        workspace.branch = Some(branch.into());
        self.inner.store.update_workspace(&workspace)?;
        Ok(())
    }
    /// The names of agents running in `path` or below it.
    fn agents_using(&self, path: &str) -> Result<Vec<String>, SessionError> {
        let mut names = Vec::new();
        for session in self.live_sessions_in(path) {
            let saved = match &session.agent_id {
                Some(agent) => self.inner.store.agent(agent)?,
                None => None,
            };
            names.push(saved.map_or(session.title, |agent| agent.name));
        }
        Ok(names)
    }
    fn save_worktree(
        &self,
        project_id: String,
        feature_id: Option<String>,
        path: String,
        label: Option<String>,
        branch: Option<String>,
    ) -> Result<Workspace, SessionError> {
        let workspace = Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            project_id,
            feature_id,
            name: name(
                label
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        Path::new(&path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("worktree")
                    }),
                "workspace",
            )?,
            path,
            kind: WorkspaceKind::Worktree,
            branch,
            missing: false,
        };
        self.inner.store.insert_workspace(&workspace)?;
        Ok(workspace)
    }
    pub fn create_worktree(&self, request: NewWorktree) -> Result<Workspace, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let repo = self.project_repo(&request.project_id)?;
        let feature = self.feature_in(&request.project_id, request.feature_id)?;
        repo.validate_branch(&request.branch)?;
        let base = self
            .inner
            .store
            .settings()?
            .worktree_location
            .map(Into::into)
            .unwrap_or(repo.default_location()?);
        let destination = request
            .path
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().into())
            .unwrap_or_else(|| base.join(git::branch_slug(&request.branch)));
        if !destination.is_absolute() || destination.file_name().is_none() || destination.exists() {
            return Err(invalid(
                "Choose a full path to a new, nonexistent worktree folder.",
            ));
        }
        let parent = destination
            .parent()
            .ok_or_else(|| invalid("Choose a worktree folder."))?;
        std::fs::create_dir_all(parent).map_err(git::GitError::from)?;
        let parent = existing_dir(&parent.to_string_lossy())?;
        let path = Path::new(&parent)
            .join(destination.file_name().unwrap())
            .to_string_lossy()
            .into_owned();
        self.check_path_free(&request.project_id, &path, None)?;
        repo.add(
            &path,
            &request.branch,
            request.new_branch,
            request.base_branch.as_deref(),
        )?;
        // Never erase newly created files on a database error. They can be imported again.
        self.save_worktree(request.project_id, feature, path.clone(), request.name, Some(request.branch))
            .map_err(|e| invalid(&format!("Git created '{path}', but saving the workspace failed: {e}. Import the existing worktree to recover.")))
    }
    pub fn import_worktree(&self, request: ImportWorktree) -> Result<Workspace, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let repo = self.project_repo(&request.project_id)?;
        let feature = self.feature_in(&request.project_id, request.feature_id)?;
        let path = existing_dir(&request.path)?;
        let entry = repo
            .worktrees()?
            .into_iter()
            .find(|w| git::same_path(&w.path, &path))
            .ok_or_else(|| invalid("This folder is not a registered worktree of this project."))?;
        if entry.main || entry.bare {
            return Err(invalid(
                "Add the main repository as a project root workspace.",
            ));
        }
        self.check_path_free(&request.project_id, &path, None)?;
        self.save_worktree(
            request.project_id,
            feature,
            path,
            request.name,
            entry.branch,
        )
    }
    fn live_sessions_in(&self, path: &str) -> Vec<SessionInfo> {
        // Include aliases saved under other projects, and legacy sessions without an agent ID.
        let target = Path::new(path)
            .canonicalize()
            .unwrap_or_else(|_| path.into());
        self.list()
            .into_iter()
            .filter(|s| {
                is_live(s)
                    && (git::same_path(&s.cwd, path)
                        || Path::new(&s.cwd)
                            .canonicalize()
                            .unwrap_or_else(|_| s.cwd.clone().into())
                            .starts_with(&target))
            })
            .collect()
    }
    fn require_worktree_stopped(&self, path: &str) -> Result<(), SessionError> {
        if !self.live_sessions_in(path).is_empty() {
            return Err(invalid(
                "Stop all running agents in this worktree before removing or pruning it.",
            ));
        }
        Ok(())
    }
    fn removal_preview(&self, id: &str) -> Result<RemovalPreview, SessionError> {
        let workspace = self.workspace(id)?;
        if workspace.kind != WorkspaceKind::Worktree {
            return Err(invalid("Only linked worktrees can be removed from disk."));
        }
        let repo = self.project_repo(&workspace.project_id)?;
        let entry = repo.worktrees()?.into_iter().find(|w| git::same_path(&w.path, &workspace.path))
            .ok_or_else(|| invalid("This worktree is no longer registered. Forget its saved workspace if no longer needed."))?;
        if entry.main || entry.bare {
            return Err(invalid("The main repository cannot be removed."));
        }
        if entry.locked {
            return Err(invalid(
                "This worktree is locked. Unlock it outside the app before removal.",
            ));
        }
        if entry.missing {
            return Err(invalid(
                "This worktree was deleted outside the app. Review and prune its stale registration instead.",
            ));
        }
        self.require_worktree_stopped(&workspace.path)?;
        // A running Git child holds its folder open on Windows, which is D33's concern again.
        let tree = Path::new(&workspace.path).canonicalize();
        if tree.is_ok_and(|tree| lock(&self.inner.git_busy).contains_key(&tree)) {
            return Err(invalid(
                "A Git action is running in this worktree. Wait for it to finish before removing it.",
            ));
        }
        let status = Git::detect(Path::new(&workspace.path))?
            .ok_or_else(|| invalid("The worktree is no longer a Git repository."))?
            .status(true)?;
        Ok(RemovalPreview {
            workspace_id: id.into(),
            worktree: entry,
            status,
        })
    }
    pub fn preview_worktree_removal(&self, id: &str) -> Result<RemovalPreview, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        self.removal_preview(id)
    }
    pub fn remove_worktree(&self, request: RemoveWorktree) -> Result<RemovalResult, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let current = self.removal_preview(&request.preview.workspace_id)?;
        if current != request.preview {
            return Err(invalid(
                "The worktree changed since review. Reload the removal preview and confirm again.",
            ));
        }
        if !current.status.files.is_empty() && !request.confirm_changes {
            return Err(invalid(
                "This worktree has uncommitted, untracked or ignored files. Explicitly confirm their deletion first.",
            ));
        }
        let workspace = self.workspace(&current.workspace_id)?;
        let repo = self.project_repo(&workspace.project_id)?;
        let agents = self.inner.store.agents_in_workspace(&workspace.id)?;
        let finished = self.sessions_of(&agents.iter().map(|a| a.id.as_str()).collect());
        repo.remove(&workspace.path, request.confirm_changes)?;
        self.inner.store.delete_workspace(&workspace.id)?;
        for session in finished {
            self.close(session.id)?;
        }
        let warning = if request.delete_branch {
            current
                .worktree
                .branch
                .as_deref()
                .and_then(|branch| {
                    repo.delete_branch(branch, request.confirm_unmerged_branch)
                        .err()
                })
                .map(|e| format!("Worktree removed; branch kept: {e}"))
        } else {
            None
        };
        Ok(RemovalResult { warning })
    }
    /// Explicit user request only. Check the reviewed missing registrations again before prune.
    pub fn prune_worktrees(
        &self,
        project_id: &str,
        expected_paths: Vec<String>,
    ) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let repo = self.project_repo(project_id)?;
        let entries = repo.worktrees()?;
        let missing: Vec<_> = entries
            .iter()
            .filter(|w| w.missing && !w.main && !w.locked)
            .map(|w| w.path.clone())
            .collect();
        if missing.is_empty() || missing != expected_paths {
            return Err(invalid(
                "The missing worktrees changed. Refresh and review them before pruning.",
            ));
        }
        for path in &missing {
            self.require_worktree_stopped(path)?;
        }
        repo.prune()?;
        // Saved workspaces remain visible and missing until explicitly forgotten.
        Ok(())
    }
}
