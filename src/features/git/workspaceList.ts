// The Git sidebar's rules: what its rows say, what Fetch covers, and what a review points at.

import type { GitStatus, Repository } from "../../services/git";
import type { Workspace } from "../../services/projects";

/** What the Git tab shows. */
export interface Review {
  workspaceId: string | null;
  /** The agent docked beside the changes, if any. */
  agentId: string | null;
}

/** `undefined` until the first answer; `null` isn't a Git repository; `"error"` couldn't be read. */
export type WorkspaceStatus = GitStatus | null | "error" | undefined;

const isRepository = (status: WorkspaceStatus): status is GitStatus => !!status && status !== "error";

export function workspaceDetail(status: WorkspaceStatus): string {
  if (status === undefined) return "…";
  if (status === "error") return "Unavailable";
  if (status === null) return "Not a Git repository";
  const count = status.files.length;
  const changes = count === 0 ? "clean" : count === 1 ? "1 file" : `${count} files`;
  const tracking = status.ahead || status.behind ? ` · ↑${status.ahead ?? 0} ↓${status.behind ?? 0}` : "";
  return `${status.branch ?? "Detached HEAD"} · ${changes}${tracking}`;
}

/**
 * The workspaces to fetch in, for a whole project: worktrees of the project's repository share their
 * remote-tracking refs, so one of them is enough. Any other repository gets its own fetch.
 */
export function fetchTargets(
  workspaces: readonly Workspace[],
  statuses: Readonly<Record<string, WorkspaceStatus>>,
  repository: Repository | null,
): Workspace[] {
  const worktrees = new Set(repository?.worktrees.map((w) => w.path));
  let projectRepository = false;
  return workspaces.filter((workspace) => {
    if (workspace.missing || !isRepository(statuses[workspace.id])) return false;
    if (!worktrees.has(workspace.path)) return true;
    if (projectRepository) return false;
    projectRepository = true;
    return true;
  });
}

/** Drops what no longer exists. The same object comes back when nothing changed. */
export function reconcileReview(review: Review, workspaces: ReadonlySet<string>, agents: ReadonlySet<string>): Review {
  if (review.workspaceId !== null && !workspaces.has(review.workspaceId)) return { workspaceId: null, agentId: null };
  if (review.agentId !== null && !agents.has(review.agentId)) return { ...review, agentId: null };
  return review;
}
