import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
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
export interface Repository { branches: string[]; currentBranch: string | null; worktrees: Worktree[]; defaultLocation: string }
export interface RemovalPreview { workspaceId: string; worktree: Worktree; status: GitStatus }
export interface FileChange {
  /** `A`, `M`, `D`, `R`, `T`; `U` for a conflict, `?` for untracked. */
  status: string;
  path: string;
  originalPath: string | null;
  added: number | null;
  deleted: number | null;
  binary: boolean;
  /** How much of its uncommitted work is staged; null when it has none. */
  staged: "all" | "some" | "none" | null;
}
export interface WorkspaceChanges {
  /** Absolute work-tree root, including when the workspace is a subfolder. */
  repoRoot: string;
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  files: FileChange[];
  totalFiles: number;
  /** From all of `git status`, whatever `files` shows. */
  stagedFiles: number;
  conflicts: boolean;
}
export interface FilePatch { patch: string; truncated: boolean }
/** A changed range from `git diff -U0`, in lines from 1. With no lines, it's the line it follows. */
export interface Hunk { baseStart: number; baseLines: number; currentStart: number; currentLines: number }
/** Both sides for the highlighted view, or why Git output has to stand in for it. */
export type FileSides =
  /** `hunks` is empty when a side is empty: all of the other side is the change. */
  | { kind: "available"; base: string; current: string; hunks: Hunk[] }
  | { kind: "unavailable"; reason: string };
/** An action that changes files under running agents asks first, and this is the question. */
export type GuardedAction = { kind: "done" } | { kind: "agentsRunning"; agents: string[] };
export const projectGit = (id: string) => invoke<Repository | null>("project_git", { id });
export const workspaceGit = (id: string) => invoke<GitStatus | null>("workspace_git", { id });
export const workspaceChanges = (id: string) => invoke<WorkspaceChanges | null>("workspace_changes", { id });
export const filePatch = (id: string, path: string, originalPath: string | null) =>
  invoke<FilePatch>("file_patch", { id, path, originalPath });
export const fileSides = (id: string, path: string, originalPath: string | null) =>
  invoke<FileSides>("file_sides", { id, path, originalPath });
export const stagePaths = (id: string, paths: string[]) => invoke<void>("stage_paths", { id, paths });
export const unstagePaths = (id: string, paths: string[]) => invoke<void>("unstage_paths", { id, paths });
/** Resolves to Git's one-line summary of the new commit. */
export const commit = (id: string, message: string) => invoke<string>("commit", { id, message });
/** An agent finished a turn, so files in this workspace may have changed. */
export const onWorkspaceChanged = (handler: (workspaceId: string) => void): Promise<UnlistenFn> =>
  listen<string>("workspace-changed", (event) => handler(event.payload));
export const createWorktree = (request: {
  projectId: string; featureId: string | null; name: string | null;
  branch: string; newBranch: boolean; baseBranch?: string; path: string | null;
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

export interface GitOperation {
  id: string;
  workspaceId: string;
  workspaceName: string;
  path: string;
  action: string;
}
export const fetch = (id: string) => invoke<void>("fetch", { id });
export const pull = (id: string, confirmRunning: boolean) => invoke<GuardedAction>("pull", { id, confirmRunning });
export const push = (id: string) => invoke<void>("push", { id });
export const gitOperations = () => invoke<GitOperation[]>("git_operations");
/** Uses the operation ID, so a late Cancel cannot stop a subsequent action. */
export const cancelGitOperation = (id: string) => invoke<void>("cancel_git_operation", { id });
export const onGitOperationsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen("git-operations-changed", handler);
