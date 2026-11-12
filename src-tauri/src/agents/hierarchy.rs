//! Projects, features and workspaces: saved records plus the rules that tie them to running
//! sessions. Nothing here creates, moves or deletes anything on disk.
use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

use super::configuration::{invalid, is_live, name};
use super::session_manager::{lock, resolve_cwd};
use super::{SessionError, SessionManager};
use crate::domain::{Agent, Feature, Project, Tree, Workspace, WorkspaceKind};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProject {
    pub name: String,
    pub root_path: String,
    /// Also create the project root workspace.
    pub add_root_workspace: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUpdate {
    pub name: String,
    pub root_path: String,
    pub default_branch: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFeature {
    pub project_id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorkspace {
    pub project_id: String,
    pub feature_id: Option<String>,
    /// Defaults to "root" for the project root, else the folder name.
    pub name: Option<String>,
    pub kind: WorkspaceKind,
    /// Required for `plain`; the project root is used for `main`.
    pub path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceUpdate {
    pub name: String,
    pub feature_id: Option<String>,
    pub path: String,
}

/// Startup reconciliation (Spec §4), also applied on every read so the flag is never stale:
/// a workspace whose folder is gone is shown as missing, never deleted. Agents need no
/// reconciling: run state lives only in memory, so after a restart every agent is stopped.
pub fn reconcile(mut tree: Tree, is_dir: impl Fn(&Path) -> bool) -> Tree {
    for workspace in &mut tree.workspaces {
        workspace.missing = !is_dir(Path::new(&workspace.path));
    }
    tree
}

/// An existing folder as an absolute, canonical path usable as a child's working directory.
pub(super) fn existing_dir(path: &str) -> Result<String, SessionError> {
    let path = Path::new(path.trim());
    if path.as_os_str().is_empty() {
        return Err(invalid("Enter a folder."));
    }
    if !path.is_absolute() {
        return Err(invalid("Enter the folder's full path."));
    }
    let path = resolve_cwd(path)?
        .canonicalize()
        .map_err(|_| invalid("Cannot resolve the folder."))?;
    let path = path.to_string_lossy().into_owned();
    // std canonicalize returns verbatim Windows paths; cmd.exe cannot use those as cwd.
    #[cfg(windows)]
    let path = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_string()
    };
    Ok(path)
}

fn folder_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

impl SessionManager {
    pub fn tree(&self) -> Result<Tree, SessionError> {
        Ok(reconcile(self.inner.store.load()?, Path::is_dir))
    }

    pub(super) fn project(&self, id: &str) -> Result<Project, SessionError> {
        self.inner
            .store
            .project(id)?
            .ok_or_else(|| invalid("That project no longer exists."))
    }

    pub(super) fn workspace(&self, id: &str) -> Result<Workspace, SessionError> {
        self.inner
            .store
            .workspace(id)?
            .ok_or_else(|| invalid("That workspace no longer exists."))
    }

    /// `None`, or a feature of `project_id`.
    pub(super) fn feature_in(
        &self,
        project_id: &str,
        feature_id: Option<String>,
    ) -> Result<Option<String>, SessionError> {
        let Some(id) = feature_id.filter(|f| !f.is_empty()) else {
            return Ok(None);
        };
        match self.inner.store.feature(&id)? {
            Some(feature) if feature.project_id == project_id => Ok(Some(id)),
            _ => Err(invalid("That feature no longer exists in this project.")),
        }
    }

    /// Fails while any of `agents` is running; otherwise returns their finished sessions.
    fn require_stopped(&self, agents: &[Agent], message: &str) -> Result<Vec<u64>, SessionError> {
        let ids: HashSet<&str> = agents.iter().map(|a| a.id.as_str()).collect();
        let sessions = self.sessions_of(&ids);
        if sessions.iter().any(is_live) {
            return Err(invalid(message));
        }
        Ok(sessions.into_iter().map(|s| s.id).collect())
    }

    pub(super) fn check_path_free(
        &self,
        project_id: &str,
        path: &str,
        except: Option<&str>,
    ) -> Result<(), SessionError> {
        let taken = self
            .inner
            .store
            .workspaces_in_project(project_id)?
            .into_iter()
            .any(|w| crate::git::same_path(&w.path, path) && Some(w.id.as_str()) != except);
        if taken {
            return Err(SessionError::Configuration(format!(
                "This project already has a workspace for '{path}'."
            )));
        }
        Ok(())
    }

    pub fn create_project(&self, request: NewProject) -> Result<Project, SessionError> {
        let name = name(&request.name, "project")?;
        let root_path = existing_dir(&request.root_path)?;
        let project = Project {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            root_path,
            default_branch: None,
        };
        let root = request.add_root_workspace.then(|| Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: project.id.clone(),
            feature_id: None,
            name: "root".into(),
            path: project.root_path.clone(),
            kind: WorkspaceKind::Main,
            branch: None,
            missing: false,
        });
        let _lifecycle = lock(&self.inner.lifecycle);
        self.inner.store.insert_project(&project, root.as_ref())?;
        Ok(project)
    }

    /// Renames and/or moves the project root. The root workspace follows the root, so moving
    /// it is refused while that workspace has running agents. An unchanged root may be missing.
    pub fn update_project(&self, id: &str, update: ProjectUpdate) -> Result<Project, SessionError> {
        let name = name(&update.name, "project")?;
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut project = self.project(id)?;
        if update.root_path.trim() != project.root_path {
            let root_path = existing_dir(&update.root_path)?;
            if root_path != project.root_path {
                let main = self
                    .inner
                    .store
                    .workspaces_in_project(id)?
                    .into_iter()
                    .find(|w| w.kind == WorkspaceKind::Main);
                if let Some(main) = main {
                    self.check_path_free(id, &root_path, Some(&main.id))?;
                    self.require_stopped(
                        &self.inner.store.agents_in_workspace(&main.id)?,
                        "Stop the agents in the project root before changing its folder.",
                    )?;
                }
                project.root_path = root_path;
            }
        }
        project.name = name;
        project.default_branch = update
            .default_branch
            .map(|branch| branch.trim().to_string())
            .filter(|branch| !branch.is_empty());
        self.inner.store.update_project(&project)?;
        Ok(project)
    }

    /// Forgets the project and everything under it. Refused while any of its agents runs.
    pub fn delete_project(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let finished = self.require_stopped(
            &self.inner.store.agents_in_project(id)?,
            "Stop this project's agents before deleting it.",
        )?;
        if !self.inner.store.delete_project(id)? {
            return Err(invalid("That project no longer exists."));
        }
        for session in finished {
            self.close(session)?;
        }
        Ok(())
    }

    pub fn create_feature(&self, request: NewFeature) -> Result<Feature, SessionError> {
        let name = name(&request.name, "feature")?;
        let _lifecycle = lock(&self.inner.lifecycle);
        self.project(&request.project_id)?;
        let feature = Feature {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: request.project_id,
            name,
        };
        self.inner.store.insert_feature(&feature)?;
        Ok(feature)
    }

    pub fn rename_feature(&self, id: &str, value: &str) -> Result<(), SessionError> {
        let name = name(value, "feature")?;
        if !self.inner.store.rename_feature(id, &name)? {
            return Err(invalid("That feature no longer exists."));
        }
        Ok(())
    }

    /// Its workspaces stay, directly under the project; running agents are unaffected.
    pub fn delete_feature(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        if !self.inner.store.delete_feature(id)? {
            return Err(invalid("That feature no longer exists."));
        }
        Ok(())
    }

    pub fn create_workspace(&self, request: NewWorkspace) -> Result<Workspace, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let project = self.project(&request.project_id)?;
        let feature_id = self.feature_in(&project.id, request.feature_id)?;
        let path = match request.kind {
            WorkspaceKind::Main => {
                let has_root = self
                    .inner
                    .store
                    .workspaces_in_project(&project.id)?
                    .iter()
                    .any(|w| w.kind == WorkspaceKind::Main);
                if has_root {
                    return Err(invalid("This project already has a root workspace."));
                }
                existing_dir(&project.root_path)?
            }
            WorkspaceKind::Plain => existing_dir(request.path.as_deref().unwrap_or_default())?,
            WorkspaceKind::Worktree => {
                return Err(invalid(
                    "Use Create worktree or Import worktree so Git can validate the folder.",
                ));
            }
        };
        self.check_path_free(&project.id, &path, None)?;
        let name = match request.name.as_deref().map(str::trim) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ if request.kind == WorkspaceKind::Main => "root".into(),
            _ => folder_name(&path),
        };
        let workspace = Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: project.id,
            feature_id,
            name,
            path,
            kind: request.kind,
            branch: None,
            missing: false,
        };
        self.inner.store.insert_workspace(&workspace)?;
        Ok(workspace)
    }

    /// Renames, regroups, or points the workspace at another folder (e.g. to fix a missing
    /// one). Changing the folder is refused while its agents run.
    pub fn update_workspace(
        &self,
        id: &str,
        update: WorkspaceUpdate,
    ) -> Result<Workspace, SessionError> {
        let name = name(&update.name, "workspace")?;
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut workspace = self.workspace(id)?;
        workspace.feature_id = self.feature_in(&workspace.project_id, update.feature_id)?;
        if update.path.trim() != workspace.path {
            if workspace.kind == WorkspaceKind::Worktree {
                return Err(invalid(
                    "Worktree folders are managed by Git; import the new location as a workspace.",
                ));
            }
            if workspace.kind == WorkspaceKind::Main {
                return Err(invalid(
                    "The root workspace follows the project's root folder. Edit the project to change it.",
                ));
            }
            let path = existing_dir(&update.path)?;
            if path != workspace.path {
                self.check_path_free(&workspace.project_id, &path, Some(id))?;
                self.require_stopped(
                    &self.inner.store.agents_in_workspace(id)?,
                    "Stop this workspace's agents before changing its folder.",
                )?;
                workspace.path = path;
            }
        }
        workspace.name = name;
        self.inner.store.update_workspace(&workspace)?;
        workspace.missing = !Path::new(&workspace.path).is_dir();
        Ok(workspace)
    }

    /// Shows the workspace's folder in the OS file browser.
    pub fn open_workspace_folder(&self, id: &str) -> Result<(), SessionError> {
        let workspace = self.workspace(id)?;
        let path = Path::new(&workspace.path);
        if !path.is_dir() {
            return Err(invalid(&format!(
                "The folder {} no longer exists.",
                workspace.path
            )));
        }
        crate::platform::files::open_in_file_browser(path)
            .map_err(|e| invalid(&format!("Couldn't open the file browser: {e}")))
    }

    /// Forgets the workspace and its agents; the folder stays. Refused while its agents run.
    pub fn delete_workspace(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let finished = self.require_stopped(
            &self.inner.store.agents_in_workspace(id)?,
            "Stop this workspace's agents before deleting it.",
        )?;
        if !self.inner.store.delete_workspace(id)? {
            return Err(invalid("That workspace no longer exists."));
        }
        for session in finished {
            self.close(session)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ProviderId, Workspace};
    use std::collections::BTreeMap;

    fn workspace(id: &str, path: &str) -> Workspace {
        Workspace {
            id: id.into(),
            project_id: "p".into(),
            feature_id: None,
            name: id.into(),
            path: path.into(),
            kind: WorkspaceKind::Plain,
            branch: None,
            missing: false,
        }
    }

    #[test]
    fn reconcile_marks_missing_folders_and_keeps_everything() {
        let agent = Agent {
            id: "a".into(),
            name: "a".into(),
            provider: ProviderId::Custom,
            workspace_id: "gone".into(),
            executable: Some("cmd".into()),
            extra_args: vec![],
            env_overrides: BTreeMap::new(),
            last_provider_session_id: None,
            notifications_enabled: true,
        };
        let mut stale = workspace("back", "/restored");
        stale.missing = true; // A stale flag must be recomputed, not trusted.
        let tree = Tree {
            projects: vec![],
            features: vec![],
            workspaces: vec![
                workspace("here", "/exists"),
                workspace("gone", "/deleted"),
                stale,
            ],
            agents: vec![agent.clone()],
        };
        let tree = reconcile(tree, |p| p != Path::new("/deleted"));
        let missing: Vec<_> = tree
            .workspaces
            .iter()
            .map(|w| (&*w.id, w.missing))
            .collect();
        assert_eq!(missing, [("here", false), ("gone", true), ("back", false)]);
        assert_eq!(tree.agents, vec![agent]);
    }

    #[test]
    fn reconcile_uses_the_real_file_system() {
        let dir = crate::storage::tests::TempDir::new();
        let present = dir.0.to_string_lossy().into_owned();
        let absent = dir.0.join("deleted").to_string_lossy().into_owned();
        let file = dir.0.join("file.txt");
        std::fs::write(&file, "x").unwrap();
        let tree = Tree {
            workspaces: vec![
                workspace("present", &present),
                workspace("absent", &absent),
                workspace("file", &file.to_string_lossy()),
            ],
            ..Tree::default()
        };
        let flags: Vec<_> = reconcile(tree, Path::is_dir)
            .workspaces
            .into_iter()
            .map(|w| w.missing)
            .collect();
        assert_eq!(flags, [false, true, true]);
    }

    #[test]
    fn existing_dir_requires_an_absolute_existing_folder() {
        let dir = crate::storage::tests::TempDir::new();
        let path = existing_dir(&format!("  {}  ", dir.0.display())).unwrap();
        assert!(Path::new(&path).is_absolute());
        assert!(!path.starts_with(r"\\?\"));
        assert!(existing_dir("").is_err());
        assert!(existing_dir("relative/dir").is_err());
        assert!(existing_dir(&dir.0.join("nope").to_string_lossy()).is_err());
    }

    #[test]
    fn folder_name_is_the_last_component() {
        let dir = std::env::temp_dir().join("my project");
        assert_eq!(folder_name(&dir.to_string_lossy()), "my project");
    }
}
