//! Coordinates Git side effects with saved configuration and the agent-start lifecycle lock.
use super::configuration::{invalid, is_live, name};
use super::hierarchy::existing_dir;
use super::session_manager::lock;
use super::{SessionError, SessionManager};
use crate::domain::{Workspace, WorkspaceKind};
use crate::git::{self, Git, Repository, Status, Worktree};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorktree {
    pub project_id: String,
    pub feature_id: Option<String>,
    pub name: Option<String>,
    pub branch: String,
    pub new_branch: bool,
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
            worktrees: repo.worktrees()?,
            default_location,
        }))
    }
    pub fn workspace_git(&self, id: &str) -> Result<Option<Status>, SessionError> {
        // On Windows even a read-only Git child can hold its cwd open. Serialize reads with
        // removal so our own status refresh cannot make worktree removal fail with EBUSY.
        let _lifecycle = lock(&self.inner.lifecycle);
        let workspace = self.workspace(id)?;
        if !Path::new(&workspace.path).is_dir() {
            return Err(invalid(
                "The workspace folder is missing. Restore it, or review stale worktree registrations below.",
            ));
        }
        let Some(repo) = Git::detect(Path::new(&workspace.path))? else {
            return Ok(None);
        };
        Ok(Some(repo.status(false)?))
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
        repo.add(&path, &request.branch, request.new_branch)?;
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
    fn require_worktree_stopped(&self, path: &str) -> Result<(), SessionError> {
        // Include aliases saved under other projects, and legacy sessions without an agent ID.
        let target = Path::new(path)
            .canonicalize()
            .unwrap_or_else(|_| path.into());
        if self.list().iter().any(|s| {
            is_live(s)
                && (git::same_path(&s.cwd, path)
                    || Path::new(&s.cwd)
                        .canonicalize()
                        .unwrap_or_else(|_| s.cwd.clone().into())
                        .starts_with(&target))
        }) {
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
