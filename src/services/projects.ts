// Typed wrappers over src-tauri/src/commands/projects.rs (and the feature commands in git.rs).
import { invoke } from "@tauri-apps/api/core";
import type { Agent } from "./agents";

/** A named group of repos, which features can span. */
export interface Project {
  id: string;
  name: string;
}
/** A root folder plus everything organized under it. Non-Git folders are allowed. */
export interface Repo {
  id: string;
  /** Null shows the repo at the top level, outside any project. */
  projectId: string | null;
  name: string;
  rootPath: string;
  /** Preselected as the base of new worktrees; null means whichever branch is checked out. */
  defaultBranch: string | null;
}
/** One branch across some of a project's repos, with a folder for feature-level agents. */
export interface Feature {
  id: string;
  projectId: string;
  name: string;
  branch: string;
  folder: string;
}
/** `feature` is a feature's folder: it belongs to no repo. */
export type WorkspaceKind = "main" | "worktree" | "plain" | "feature";
export interface Workspace {
  id: string;
  /** Null only for a feature's folder. */
  repoId: string | null;
  featureId: string | null;
  name: string;
  path: string;
  kind: WorkspaceKind;
  branch: string | null;
  /** The folder no longer exists (derived at read time, never stored). */
  missing: boolean;
}
export interface Tree {
  projects: Project[];
  repos: Repo[];
  features: Feature[];
  workspaces: Workspace[];
  agents: Agent[];
}
export interface NewWorkspace {
  repoId: string;
  featureId: string | null;
  name: string | null;
  kind: WorkspaceKind;
  path: string | null;
}
export interface WorkspaceUpdate {
  name: string;
  featureId: string | null;
  path: string;
}
export interface NewFeature {
  projectId: string;
  name: string;
  branch: string;
  repoIds: string[];
  /** Null uses the feature base folder + the feature name. */
  folder: string | null;
}

export const getTree = () => invoke<Tree>("get_tree");

export const createProject = (name: string) => invoke<Project>("create_project", { request: { name } });
export const renameProject = (id: string, name: string) => invoke<void>("rename_project", { id, name });
export const deleteProject = (id: string) => invoke<void>("delete_project", { id });

export const createRepo = (request: { name: string; rootPath: string; addRootWorkspace: boolean; projectId: string | null }) =>
  invoke<Repo>("create_repo", { request });
export const updateRepo = (id: string, update: { name: string; rootPath: string; defaultBranch: string | null }) =>
  invoke<Repo>("update_repo", { id, update });
/** Moves a repo into a project, or to the top level with null. */
export const setRepoProject = (id: string, projectId: string | null) => invoke<void>("set_repo_project", { id, projectId });
export const deleteRepo = (id: string) => invoke<void>("delete_repo", { id });

/** Creates worktrees in the chosen repos; a repo that failed comes back as a warning. */
export const createFeature = (request: NewFeature) =>
  invoke<{ feature: Feature; warnings: string[] }>("create_feature", { request });
/** Puts the repo's worktree on the feature's branch in the feature, creating it if needed. */
export const addRepoToFeature = (featureId: string, repoId: string) =>
  invoke<Workspace>("add_repo_to_feature", { featureId, repoId });
export const featureBase = () => invoke<string>("feature_base");
export const renameFeature = (id: string, name: string) => invoke<void>("rename_feature", { id, name });
export const deleteFeature = (id: string) => invoke<void>("delete_feature", { id });

export const createWorkspace = (request: NewWorkspace) => invoke<Workspace>("create_workspace", { request });
export const updateWorkspace = (id: string, update: WorkspaceUpdate) =>
  invoke<Workspace>("update_workspace", { id, update });
/** Puts a repo's workspace in a feature of its project, or takes it out with null. */
export const setWorkspaceFeature = (id: string, featureId: string | null) =>
  invoke<Workspace>("set_workspace_feature", { id, featureId });
export const deleteWorkspace = (id: string) => invoke<void>("delete_workspace", { id });
export const openWorkspaceFolder = (id: string) => invoke<void>("open_workspace_folder", { id });
/** Opens a shell window outside the app in the workspace folder; "powershell" is Windows only. */
export const openWorkspaceShell = (id: string, kind: "terminal" | "powershell") => invoke<void>("open_workspace_shell", { id, kind });
export const openRepoFolder = (id: string) => invoke<void>("open_repo_folder", { id });
/** Opens a shell window outside the app in the repo's root folder; "powershell" is Windows only. */
export const openRepoShell = (id: string, kind: "terminal" | "powershell") => invoke<void>("open_repo_shell", { id, kind });
