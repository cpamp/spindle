// Typed wrappers over src-tauri/src/commands/projects.rs.
import { invoke } from "@tauri-apps/api/core";
import type { Agent } from "./agents";

export interface Project {
  id: string;
  name: string;
  rootPath: string;
  /** Preselected as the base of new worktrees; null means whichever branch is checked out. */
  defaultBranch: string | null;
}
export interface Feature {
  id: string;
  projectId: string;
  name: string;
}
export type WorkspaceKind = "main" | "worktree" | "plain";
export interface Workspace {
  id: string;
  projectId: string;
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
  features: Feature[];
  workspaces: Workspace[];
  agents: Agent[];
}
export interface NewWorkspace {
  projectId: string;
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

export const getTree = () => invoke<Tree>("get_tree");
export const createProject = (request: { name: string; rootPath: string; addRootWorkspace: boolean }) =>
  invoke<Project>("create_project", { request });
export const updateProject = (id: string, update: { name: string; rootPath: string; defaultBranch: string | null }) =>
  invoke<Project>("update_project", { id, update });
export const deleteProject = (id: string) => invoke<void>("delete_project", { id });
export const createFeature = (request: { projectId: string; name: string }) =>
  invoke<Feature>("create_feature", { request });
export const renameFeature = (id: string, name: string) => invoke<void>("rename_feature", { id, name });
export const deleteFeature = (id: string) => invoke<void>("delete_feature", { id });
export const createWorkspace = (request: NewWorkspace) => invoke<Workspace>("create_workspace", { request });
export const updateWorkspace = (id: string, update: WorkspaceUpdate) =>
  invoke<Workspace>("update_workspace", { id, update });
export const deleteWorkspace = (id: string) => invoke<void>("delete_workspace", { id });
export const openWorkspaceFolder = (id: string) => invoke<void>("open_workspace_folder", { id });
