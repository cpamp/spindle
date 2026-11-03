// The Git sidebar's rules: its workspace rows, and what a review points at as the tree changes.

import type { Agent } from "../../services/agents";
import type { GitStatus } from "../../services/git";
import type { Workspace } from "../../services/projects";

/** What the Git tab shows. No project means there are none yet. */
export interface Review {
  projectId: string | null;
  workspaceId: string | null;
  /** The agent docked beside the changes, if any. */
  agentId: string | null;
}

/** `undefined` until the first answer; `null` isn't a Git repository; `"error"` couldn't be read. */
export type WorkspaceStatus = GitStatus | null | "error" | undefined;

export interface WorkspaceRow {
  workspace: Workspace;
  detail: string;
  /** Whether an agent is running here; null with no agents. */
  agents: "running" | "stopped" | null;
  agentNames: string;
}

function detail(status: WorkspaceStatus): string {
  if (status === undefined) return "…";
  if (status === "error") return "Unavailable";
  if (status === null) return "Not a Git repository";
  const count = status.files.length;
  const changes = count === 0 ? "clean" : count === 1 ? "1 file" : `${count} files`;
  return `${status.branch ?? "Detached HEAD"} · ${changes}`;
}

export function workspaceRows(
  workspaces: readonly Workspace[],
  agents: readonly Agent[],
  statuses: Readonly<Record<string, WorkspaceStatus>>,
  isRunning: (agentId: string) => boolean,
): WorkspaceRow[] {
  return workspaces.map((workspace) => {
    const own = agents.filter((agent) => agent.workspaceId === workspace.id);
    return {
      workspace,
      detail: detail(statuses[workspace.id]),
      agents: own.length === 0 ? null : own.some((agent) => isRunning(agent.id)) ? "running" : "stopped",
      agentNames: own.map((agent) => agent.name).join(", "),
    };
  });
}

/** Drops what no longer exists. The same object comes back when nothing changed. */
export function reconcileReview(
  review: Review,
  projects: ReadonlySet<string>,
  workspaces: ReadonlySet<string>,
  agents: ReadonlySet<string>,
): Review | null {
  if (review.projectId !== null && !projects.has(review.projectId)) return null;
  if (review.workspaceId !== null && !workspaces.has(review.workspaceId)) return { ...review, workspaceId: null, agentId: null };
  if (review.agentId !== null && !agents.has(review.agentId)) return { ...review, agentId: null };
  return review;
}
