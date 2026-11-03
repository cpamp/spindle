import { describe, expect, it } from "vitest";
import type { Agent } from "../../services/agents";
import type { GitStatus } from "../../services/git";
import type { Workspace } from "../../services/projects";
import { reconcileReview, workspaceRows, type Review } from "./workspaceList";

const workspace = (id: string) => ({ id, name: id }) as Workspace;
const agent = (id: string, workspaceId: string) => ({ id, name: id, workspaceId }) as Agent;
const status = (branch: string | null, files = 0) =>
  ({ branch, files: Array.from({ length: files }, () => ({ status: "M", path: "f", originalPath: null })) }) as GitStatus;

describe("workspaceRows", () => {
  it("describes each workspace's branch and changes", () => {
    const rows = workspaceRows(
      ["a", "b", "c", "d", "e", "f"].map(workspace),
      [],
      { a: status("main", 2), b: status("dev", 1), c: status(null), d: null, e: "error" },
      () => false,
    );
    expect(rows.map((r) => r.detail)).toEqual([
      "main · 2 files",
      "dev · 1 file",
      "Detached HEAD · clean",
      "Not a Git repository",
      "Unavailable",
      "…",
    ]);
  });

  it("shows whether an agent is running, and names them all", () => {
    const rows = workspaceRows(
      ["a", "b", "c"].map(workspace),
      [agent("x", "a"), agent("y", "a"), agent("z", "b")],
      {},
      (id) => id === "y",
    );
    expect(rows.map((r) => [r.agents, r.agentNames])).toEqual([
      ["running", "x, y"],
      ["stopped", "z"],
      [null, ""],
    ]);
  });
});

describe("reconcileReview", () => {
  const review: Review = { projectId: "p", workspaceId: "w", agentId: "a" };
  const set = (...ids: string[]) => new Set(ids);

  it("keeps the same object when everything exists", () => {
    expect(reconcileReview(review, set("p"), set("w"), set("a"))).toBe(review);
  });

  it("clears a deleted agent, or a deleted workspace and its agent", () => {
    expect(reconcileReview(review, set("p"), set("w"), set())).toEqual({ projectId: "p", workspaceId: "w", agentId: null });
    expect(reconcileReview(review, set("p"), set(), set("a"))).toEqual({ projectId: "p", workspaceId: null, agentId: null });
  });

  it("leaves the review of a deleted project", () => {
    expect(reconcileReview(review, set(), set(), set())).toBeNull();
  });
});
