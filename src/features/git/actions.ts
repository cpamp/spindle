// Pure rules for the Changes pane's Git actions (Phase 8c).

import type { FileChange } from "../../services/git";

/** A partly staged file counts as not staged, so clicking it stages the rest. */
export const isStaged = (file: FileChange): boolean => file.staged === "all";

/** Staging a conflict would mark it resolved, whatever the file contains. */
export const canStage = (file: FileChange): boolean => file.status !== "U";

/** A rename stages or unstages both names, or only half of it moves. The backend skips a gone one. */
export const pathsOf = (file: FileChange): string[] =>
  file.originalPath ? [file.path, file.originalPath] : [file.path];

export const stagedCount = (count: number): string =>
  count === 0 ? "Nothing staged" : count === 1 ? "1 file staged" : `${count} files staged`;

export function runningMessage(agents: string[], action = "Switching"): string {
  if (agents.length === 1) return `${agents[0]} is running in this work tree. ${action} changes files underneath it.`;
  const names = `${agents.slice(0, -1).join(", ")} and ${agents[agents.length - 1]}`;
  return `${names} are running in this work tree. ${action} changes files underneath them.`;
}
