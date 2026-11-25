//! Projects, repos, features and workspaces: saved records plus the rules that tie them to running
//! sessions. Nothing here touches the disk except creating a new feature's folder; the Git side
//! of features (their worktrees) lives in `worktrees.rs`.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::configuration::{invalid, is_live, name};
use super::session_manager::{lock, resolve_cwd};
use super::{SessionError, SessionManager};
use crate::domain::{Agent, Feature, Project, Repo, Tree, Workspace, WorkspaceKind};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProject {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRepo {
    pub name: String,
    pub root_path: String,
    /// Also create the repo root workspace.
    pub add_root_workspace: bool,
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoUpdate {
    pub name: String,
    pub root_path: String,
    pub default_branch: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewFeature {
    pub project_id: String,
    pub name: String,
    /// Checked out in every repo of the feature; created from each repo's default branch where
    /// it doesn't exist yet.
    pub branch: String,
    /// Repos of the project to create worktrees in.
    #[serde(default)]
    pub repo_ids: Vec<String>,
    /// Full path override; absent uses the feature base folder + the feature name.
    #[serde(default)]
    pub folder: Option<String>,
}

/// A feature, plus what went wrong in the repos it couldn't be set up in. The feature exists
/// either way; a failed repo can be added again.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureCreated {
    pub feature: Feature,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorkspace {
    pub repo_id: String,
    pub feature_id: Option<String>,
    /// Defaults to "root" for the repo root, else the folder name.
    pub name: Option<String>,
    pub kind: WorkspaceKind,
    /// Required for `plain`; the repo root is used for `main`.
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

pub(super) fn folder_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

/// A folder name from free text: safe on every platform, never empty or a reserved device name.
pub(super) fn folder_slug(text: &str) -> String {
    let slug: String = text
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches(['-', '.']).to_string();
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    let stem = slug
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if slug.is_empty()
        || reserved.contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4)
    {
        format!("feature-{slug}")
    } else {
        slug
    }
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

    pub(super) fn repo(&self, id: &str) -> Result<Repo, SessionError> {
        self.inner
            .store
            .repo(id)?
            .ok_or_else(|| invalid("That repo no longer exists."))
    }

    pub(super) fn feature(&self, id: &str) -> Result<Feature, SessionError> {
        self.inner
            .store
            .feature(id)?
            .ok_or_else(|| invalid("That feature no longer exists."))
    }

    pub(super) fn workspace(&self, id: &str) -> Result<Workspace, SessionError> {
        self.inner
            .store
            .workspace(id)?
            .ok_or_else(|| invalid("That workspace no longer exists."))
    }

    /// `None`, or a feature of the repo's project.
    pub(super) fn feature_for(
        &self,
        repo: &Repo,
        feature_id: Option<String>,
    ) -> Result<Option<String>, SessionError> {
        let Some(id) = feature_id.filter(|f| !f.is_empty()) else {
            return Ok(None);
        };
        match self.inner.store.feature(&id)? {
            Some(feature) if Some(&feature.project_id) == repo.project_id.as_ref() => Ok(Some(id)),
            Some(_) => Err(invalid(
                "A repo's workspaces can only join features of the repo's project.",
            )),
            None => Err(invalid("That feature no longer exists.")),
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

    fn close_all(&self, finished: Vec<u64>) -> Result<(), SessionError> {
        for session in finished {
            self.close(session)?;
        }
        Ok(())
    }

    pub(super) fn check_path_free(
        &self,
        repo_id: &str,
        path: &str,
        except: Option<&str>,
    ) -> Result<(), SessionError> {
        let taken = self
            .inner
            .store
            .workspaces_in_repo(repo_id)?
            .into_iter()
            .any(|w| crate::git::same_path(&w.path, path) && Some(w.id.as_str()) != except);
        if taken {
            return Err(SessionError::Configuration(format!(
                "This repo already has a workspace for '{path}'."
            )));
        }
        Ok(())
    }

    pub fn create_project(&self, request: NewProject) -> Result<Project, SessionError> {
        let project = Project {
            id: uuid::Uuid::new_v4().to_string(),
            name: name(&request.name, "project")?,
        };
        self.inner.store.insert_project(&project)?;
        Ok(project)
    }

    pub fn rename_project(&self, id: &str, value: &str) -> Result<(), SessionError> {
        let name = name(value, "project")?;
        if !self.inner.store.rename_project(id, &name)? {
            return Err(invalid("That project no longer exists."));
        }
        Ok(())
    }

    /// Forgets the project and its features; its repos stay, at the top level. Refused while an
    /// agent runs in one of its feature folders. Files are untouched.
    pub fn delete_project(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let finished = self.require_stopped(
            &self.inner.store.agents_in_feature_folders_of(id)?,
            "Stop the agents in this project's feature folders before deleting it.",
        )?;
        if !self.inner.store.delete_project(id)? {
            return Err(invalid("That project no longer exists."));
        }
        self.close_all(finished)
    }

    pub fn create_repo(&self, request: NewRepo) -> Result<Repo, SessionError> {
        let name = name(&request.name, "repo")?;
        let root_path = existing_dir(&request.root_path)?;
        let _lifecycle = lock(&self.inner.lifecycle);
        let project_id = request.project_id.filter(|p| !p.is_empty());
        if let Some(project_id) = &project_id {
            self.project(project_id)?;
        }
        let repo = Repo {
            id: uuid::Uuid::new_v4().to_string(),
            project_id,
            name,
            root_path,
            default_branch: None,
        };
        let root = request.add_root_workspace.then(|| Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            repo_id: Some(repo.id.clone()),
            feature_id: None,
            name: "root".into(),
            path: repo.root_path.clone(),
            kind: WorkspaceKind::Main,
            branch: None,
            missing: false,
        });
        self.inner.store.insert_repo(&repo, root.as_ref())?;
        Ok(repo)
    }

    /// Renames and/or moves the repo root. The root workspace follows the root, so moving
    /// it is refused while that workspace has running agents. An unchanged root may be missing.
    pub fn update_repo(&self, id: &str, update: RepoUpdate) -> Result<Repo, SessionError> {
        let name = name(&update.name, "repo")?;
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut repo = self.repo(id)?;
        if update.root_path.trim() != repo.root_path {
            let root_path = existing_dir(&update.root_path)?;
            if root_path != repo.root_path {
                let main = self
                    .inner
                    .store
                    .workspaces_in_repo(id)?
                    .into_iter()
                    .find(|w| w.kind == WorkspaceKind::Main);
                if let Some(main) = main {
                    self.check_path_free(id, &root_path, Some(&main.id))?;
                    self.require_stopped(
                        &self.inner.store.agents_in_workspace(&main.id)?,
                        "Stop the agents in the repo root before changing its folder.",
                    )?;
                }
                repo.root_path = root_path;
            }
        }
        repo.name = name;
        repo.default_branch = update
            .default_branch
            .map(|branch| branch.trim().to_string())
            .filter(|branch| !branch.is_empty());
        self.inner.store.update_repo(&repo)?;
        Ok(repo)
    }

    /// Moves the repo into a project, or to the top level with `None`. Its workspaces leave the
    /// old project's features; running agents are unaffected.
    pub fn set_repo_project(
        &self,
        id: &str,
        project_id: Option<String>,
    ) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let project_id = project_id.filter(|p| !p.is_empty());
        if let Some(project_id) = &project_id {
            self.project(project_id)?;
        }
        if !self
            .inner
            .store
            .set_repo_project(id, project_id.as_deref())?
        {
            return Err(invalid("That repo no longer exists."));
        }
        Ok(())
    }

    /// Forgets the repo and everything under it. Refused while any of its agents runs.
    pub fn delete_repo(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let finished = self.require_stopped(
            &self.inner.store.agents_in_repo(id)?,
            "Stop this repo's agents before deleting it.",
        )?;
        if !self.inner.store.delete_repo(id)? {
            return Err(invalid("That repo no longer exists."));
        }
        self.close_all(finished)
    }

    /// Saves a feature and its folder (created if needed: new or empty). Call with `lifecycle`
    /// held; `worktrees.rs` adds its repos.
    pub(super) fn save_feature(
        &self,
        project_id: &str,
        name_value: &str,
        branch: &str,
        folder: Option<String>,
    ) -> Result<Feature, SessionError> {
        let feature_name = name(name_value, "feature")?;
        self.project(project_id)?;
        let branch = branch.trim();
        if branch.is_empty() {
            return Err(invalid("Enter the feature's branch."));
        }
        let folder = match folder
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
        {
            Some(folder) => std::path::PathBuf::from(folder),
            None => self.feature_base()?.join(folder_slug(&feature_name)),
        };
        if !folder.is_absolute() {
            return Err(invalid("Enter the feature folder's full path."));
        }
        if folder.exists()
            && std::fs::read_dir(&folder)
                .map(|mut entries| entries.next().is_some())
                .unwrap_or(true)
        {
            return Err(SessionError::Configuration(format!(
                "'{}' already exists. Choose a new or empty feature folder.",
                folder.display()
            )));
        }
        std::fs::create_dir_all(&folder).map_err(|e| {
            SessionError::Configuration(format!(
                "Couldn't create the feature folder '{}': {e}",
                folder.display()
            ))
        })?;
        let folder = existing_dir(&folder.to_string_lossy())?;
        let feature = Feature {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: project_id.into(),
            name: feature_name,
            branch: branch.into(),
            folder,
        };
        let workspace = Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            repo_id: None,
            feature_id: Some(feature.id.clone()),
            name: feature.name.clone(),
            path: feature.folder.clone(),
            kind: WorkspaceKind::Feature,
            branch: None,
            missing: false,
        };
        self.inner.store.insert_feature(&feature, &workspace)?;
        Ok(feature)
    }

    /// Where new feature folders go.
    pub fn feature_base(&self) -> Result<std::path::PathBuf, SessionError> {
        if let Some(location) = self.inner.store.settings()?.feature_location {
            return Ok(location.into());
        }
        std::env::home_dir()
            .map(|home| home.join("features"))
            .ok_or_else(|| invalid("Set a feature base folder in Settings."))
    }

    pub fn rename_feature(&self, id: &str, value: &str) -> Result<(), SessionError> {
        let name = name(value, "feature")?;
        if !self.inner.store.rename_feature(id, &name)? {
            return Err(invalid("That feature no longer exists."));
        }
        Ok(())
    }

    /// Its repos' workspaces stay, directly under their repos; agents in the feature folder are
    /// forgotten with it, so they must be stopped. Nothing on disk is deleted.
    pub fn delete_feature(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let finished = self.require_stopped(
            &self.inner.store.agents_in_feature_folder(id)?,
            "Stop the agents in this feature's folder before deleting it.",
        )?;
        if !self.inner.store.delete_feature(id)? {
            return Err(invalid("That feature no longer exists."));
        }
        self.close_all(finished)
    }

    /// Puts a repo's workspace in a feature of the repo's project, or takes it out with `None`.
    pub fn set_workspace_feature(
        &self,
        id: &str,
        feature_id: Option<String>,
    ) -> Result<Workspace, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut workspace = self.workspace(id)?;
        let Some(repo_id) = workspace.repo_id.clone() else {
            return Err(invalid("A feature's folder always belongs to its feature."));
        };
        workspace.feature_id = self.feature_for(&self.repo(&repo_id)?, feature_id)?;
        self.inner.store.update_workspace(&workspace)?;
        Ok(workspace)
    }

    pub fn create_workspace(&self, request: NewWorkspace) -> Result<Workspace, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let repo = self.repo(&request.repo_id)?;
        let feature_id = self.feature_for(&repo, request.feature_id)?;
        let path = match request.kind {
            WorkspaceKind::Main => {
                let has_root = self
                    .inner
                    .store
                    .workspaces_in_repo(&repo.id)?
                    .iter()
                    .any(|w| w.kind == WorkspaceKind::Main);
                if has_root {
                    return Err(invalid("This repo already has a root workspace."));
                }
                existing_dir(&repo.root_path)?
            }
            WorkspaceKind::Plain => existing_dir(request.path.as_deref().unwrap_or_default())?,
            WorkspaceKind::Worktree => {
                return Err(invalid(
                    "Use Create worktree or Import worktree so Git can validate the folder.",
                ));
            }
            WorkspaceKind::Feature => {
                return Err(invalid("Create a feature to get a feature folder."));
            }
        };
        self.check_path_free(&repo.id, &path, None)?;
        let name = match request.name.as_deref().map(str::trim) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ if request.kind == WorkspaceKind::Main => "root".into(),
            _ => folder_name(&path),
        };
        let workspace = Workspace {
            id: uuid::Uuid::new_v4().to_string(),
            repo_id: Some(repo.id),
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
        let Some(repo_id) = workspace.repo_id.clone() else {
            return Err(invalid("Rename the feature to rename its folder."));
        };
        workspace.feature_id = self.feature_for(&self.repo(&repo_id)?, update.feature_id)?;
        if update.path.trim() != workspace.path {
            if workspace.kind == WorkspaceKind::Worktree {
                return Err(invalid(
                    "Worktree folders are managed by Git; import the new location as a workspace.",
                ));
            }
            if workspace.kind == WorkspaceKind::Main {
                return Err(invalid(
                    "The root workspace follows the repo's root folder. Edit the repo to change it.",
                ));
            }
            let path = existing_dir(&update.path)?;
            if path != workspace.path {
                self.check_path_free(&repo_id, &path, Some(id))?;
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
        open_folder(&folder_still_there(&self.workspace(id)?.path)?)
    }

    /// Opens a shell window (outside the app) in the workspace's folder.
    pub fn open_workspace_shell(
        &self,
        id: &str,
        kind: crate::platform::shell_window::ShellWindow,
    ) -> Result<(), SessionError> {
        open_shell(&folder_still_there(&self.workspace(id)?.path)?, kind)
    }

    /// Opens the repo's root folder in the system file browser.
    pub fn open_repo_folder(&self, id: &str) -> Result<(), SessionError> {
        open_folder(&folder_still_there(&self.repo(id)?.root_path)?)
    }

    /// Opens a shell window (outside the app) in the repo's root folder.
    pub fn open_repo_shell(
        &self,
        id: &str,
        kind: crate::platform::shell_window::ShellWindow,
    ) -> Result<(), SessionError> {
        open_shell(&folder_still_there(&self.repo(id)?.root_path)?, kind)
    }

    /// Forgets the workspace and its agents; the folder stays. Refused while its agents run.
    pub fn delete_workspace(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        if self.workspace(id)?.kind == WorkspaceKind::Feature {
            return Err(invalid("Delete the feature to forget its folder."));
        }
        let finished = self.require_stopped(
            &self.inner.store.agents_in_workspace(id)?,
            "Stop this workspace's agents before deleting it.",
        )?;
        if !self.inner.store.delete_workspace(id)? {
            return Err(invalid("That workspace no longer exists."));
        }
        self.close_all(finished)
    }
}

fn folder_still_there(path: &str) -> Result<PathBuf, SessionError> {
    let dir = PathBuf::from(path);
    if !dir.is_dir() {
        return Err(invalid(&format!("The folder {path} no longer exists.")));
    }
    Ok(dir)
}

fn open_folder(path: &std::path::Path) -> Result<(), SessionError> {
    crate::platform::files::open_in_file_browser(path)
        .map_err(|e| invalid(&format!("Couldn't open the file browser: {e}")))
}

fn open_shell(
    path: &std::path::Path,
    kind: crate::platform::shell_window::ShellWindow,
) -> Result<(), SessionError> {
    crate::platform::shell_window::open_shell_window(path, kind)
        .map_err(|e| invalid(&format!("Couldn't open a terminal: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ProviderId, Workspace};
    use std::collections::BTreeMap;

    fn workspace(id: &str, path: &str) -> Workspace {
        Workspace {
            id: id.into(),
            repo_id: Some("p".into()),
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
            organizer_mcp_enabled: false,
            created_by_agent_id: None,
        };
        let mut stale = workspace("back", "/restored");
        stale.missing = true; // A stale flag must be recomputed, not trusted.
        let tree = Tree {
            projects: vec![],
            repos: vec![],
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
    fn folder_slug_is_safe_on_every_platform() {
        assert_eq!(folder_slug(" Checkout redesign "), "Checkout-redesign");
        assert_eq!(folder_slug("a/b\\c:d"), "a-b-c-d");
        assert_eq!(folder_slug("..."), "feature-");
        assert_eq!(folder_slug("con"), "feature-con");
        assert_eq!(folder_slug("COM1.txt"), "feature-COM1.txt");
        assert_eq!(folder_slug("Comet"), "Comet");
    }

    #[test]
    fn folder_name_is_the_last_component() {
        let dir = std::env::temp_dir().join("my project");
        assert_eq!(folder_name(&dir.to_string_lossy()), "my project");
    }
}
