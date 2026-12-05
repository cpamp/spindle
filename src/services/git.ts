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
/** Which of a file's two diffs: HEAD to the index, or the index to the work tree. */
export type Side = "staged" | "unstaged";
export interface FileChange {
  /** Staged: `A`, `M`, `D`, `R`, `C`, `T`. Unstaged: `M`, `D`, `T`, `U` for a conflict, `?` for untracked. */
  status: string;
  path: string;
  originalPath: string | null;
  added: number | null;
  deleted: number | null;
  binary: boolean;
}
export interface WorkspaceChanges {
  /** Absolute work-tree root, including when the workspace is a subfolder. */
  repoRoot: string;
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number | null;
  behind: number | null;
  /** HEAD to the index; at most 2000, of `totalStaged`. */
  staged: FileChange[];
  totalStaged: number;
  /** The index to the work tree, untracked files and conflicts; likewise limited. */
  unstaged: FileChange[];
  totalUnstaged: number;
  conflicts: boolean;
}
export interface FilePatch { patch: string; truncated: boolean }
/** A changed range from `git diff -U0`, in lines from 1. With no lines, it's the line it follows. */
export interface Hunk { baseStart: number; baseLines: number; currentStart: number; currentLines: number }
/** Both sides for the highlighted view, or why Git output has to stand in for it. */
export type FileSides =
  /**
   * `hunks` is empty when a side is empty: all of the other side is the change. The hashes are
   * each side as read, null where that side doesn't exist; writes check them.
   */
  | { kind: "available"; base: string; current: string; hunks: Hunk[]; baseHash: string | null; currentHash: string | null }
  | { kind: "unavailable"; reason: string };
/** An action that changes files under running agents asks first, and this is the question. */
export type GuardedAction = { kind: "done" } | { kind: "agentsRunning"; agents: string[] };
export const repoGit = (id: string) => invoke<Repository | null>("repo_git", { id });
export const workspaceGit = (id: string) => invoke<GitStatus | null>("workspace_git", { id });
export const workspaceChanges = (id: string) => invoke<WorkspaceChanges | null>("workspace_changes", { id });
export const filePatch = (id: string, path: string, originalPath: string | null, side: Side) =>
  invoke<FilePatch>("file_patch", { id, path, originalPath, side });
export const fileSides = (id: string, path: string, originalPath: string | null, side: Side) =>
  invoke<FileSides>("file_sides", { id, path, originalPath, side });
export const stagePaths = (id: string, paths: string[]) => invoke<void>("stage_paths", { id, paths });
export const unstagePaths = (id: string, paths: string[]) => invoke<void>("unstage_paths", { id, paths });
export const stageAll = (id: string) => invoke<void>("stage_all", { id });
export const unstageAll = (id: string) => invoke<void>("unstage_all", { id });
/**
 * Stages `text` as the whole of `path`. `expected` is the hash of the index copy it was worked out
 * from (null: there was none). Resolves to the new copy's hash, for the next change to the file.
 */
export const setIndexText = (id: string, path: string, text: string, expected: string | null) =>
  invoke<string>("set_index_text", { id, path, text, expected });
/** Saves an edit. `expected` is the disk copy's hash when it was opened; null overwrites. Resolves to the new hash. */
export const writeFile = (id: string, path: string, text: string, expected: string | null) =>
  invoke<string>("write_file", { id, path, text, expected });
/** The start of `writeFile`'s refusal when something else changed the file (`FILE_CHANGED`). */
export const FILE_CHANGED = "This file changed on disk since it was opened.";
/** Resolves to Git's one-line summary of the new commit. */
export const commit = (id: string, message: string) => invoke<string>("commit", { id, message });
/** An agent finished a turn, so files in this workspace may have changed. */
export const onWorkspaceChanged = (handler: (workspaceId: string) => void): Promise<UnlistenFn> =>
  listen<string>("workspace-changed", (event) => handler(event.payload));
export const createWorktree = (request: {
  repoId: string; featureId: string | null; name: string | null;
  branch: string; newBranch: boolean; baseBranch?: string; path: string | null;
}) => invoke<Workspace>("create_worktree", { request });
export const importWorktree = (request: {
  repoId: string; featureId: string | null; name: string | null; path: string;
}) => invoke<Workspace>("import_worktree", { request });
export const previewRemoval = (id: string) => invoke<RemovalPreview>("preview_worktree_removal", { id });
export const removeWorktree = (request: {
  preview: RemovalPreview; confirmChanges: boolean; deleteBranch: boolean; confirmUnmergedBranch: boolean;
}) => invoke<{ warning: string | null }>("remove_worktree", { request });
export const pruneWorktrees = (repoId: string, expectedPaths: string[]) =>
  invoke<void>("prune_worktrees", { repoId, expectedPaths });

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
