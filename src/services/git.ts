import { invoke } from "@tauri-apps/api/core";
import type { Workspace } from "./projects";

export interface Worktree {
  path: string;
  branch: string | null;
  head: string | null;
  main: boolean;
  bare: boolean;
  locked: boolean;
  prunable: boolean;
  missing: boolean;
}
export interface ChangedFile { status: string; path: string; originalPath: string | null }
export interface GitStatus {
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  files: ChangedFile[];
}
export interface Repository { branches: string[]; worktrees: Worktree[]; defaultLocation: string }
export interface RemovalPreview { workspaceId: string; worktree: Worktree; status: GitStatus }
export const projectGit = (id: string) => invoke<Repository | null>("project_git", { id });
export const workspaceGit = (id: string) => invoke<GitStatus | null>("workspace_git", { id });
export const createWorktree = (request: {
  projectId: string; featureId: string | null; name: string | null;
  branch: string; newBranch: boolean; path: string | null;
}) => invoke<Workspace>("create_worktree", { request });
export const importWorktree = (request: {
  projectId: string; featureId: string | null; name: string | null; path: string;
}) => invoke<Workspace>("import_worktree", { request });
export const previewRemoval = (id: string) => invoke<RemovalPreview>("preview_worktree_removal", { id });
export const removeWorktree = (request: {
  preview: RemovalPreview; confirmChanges: boolean; deleteBranch: boolean; confirmUnmergedBranch: boolean;
}) => invoke<{ warning: string | null }>("remove_worktree", { request });
export const pruneWorktrees = (projectId: string, expectedPaths: string[]) =>
  invoke<void>("prune_worktrees", { projectId, expectedPaths });
