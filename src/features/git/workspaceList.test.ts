import { describe, expect, it } from "vitest";
import type { GitStatus, Repository } from "../../services/git";
import type { Workspace } from "../../services/projects";
import { fetchTargets, reconcileReview, workspaceDetail, type Review } from "./workspaceList";

const workspace = (id: string, missing = false) => ({ id, name: id, path: `/r/${id}`, missing }) as Workspace;
const status = (branch: string | null, files = 0, ahead: number | null = null, behind: number | null = null) =>
  ({ branch, ahead, behind, files: Array.from({ length: files }, () => ({ status: "M", path: "f", originalPath: null })) }) as GitStatus;

describe("workspaceDetail", () => {
  it("describes the branch, changes and any distance from upstream", () => {
    expect(workspaceDetail(status("main", 2))).toBe("main · 2 files");
    expect(workspaceDetail(status("dev", 1, 0, 0))).toBe("dev · 1 file");
    expect(workspaceDetail(status("dev", 0, 2, 0))).toBe("dev · clean · ↑2 ↓0");
    expect(workspaceDetail(status(null))).toBe("Detached HEAD · clean");
  });

  it("describes workspaces it can't read", () => {
    expect(workspaceDetail(null)).toBe("Not a Git repository");
    expect(workspaceDetail("error")).toBe("Unavailable");
    expect(workspaceDetail(undefined)).toBe("…");
  });
});

describe("fetchTargets", () => {
  const repository = { worktrees: [{ path: "/r/main" }, { path: "/r/auth" }] } as Repository;
  const ids = (list: Workspace[]) => list.map((w) => w.id);

  it("fetches once for the project's worktrees, and once for each other repository", () => {
    const list = ["main", "auth", "other", "another"].map((id) => workspace(id));
    const statuses = { main: status("main"), auth: status("auth"), other: status("x"), another: status("y") };
    expect(ids(fetchTargets(list, statuses, repository))).toEqual(["main", "other", "another"]);
  });

  it("leaves out what can't be fetched", () => {
    const list = [workspace("gone", true), workspace("plain"), workspace("broken"), workspace("unread")];
    const statuses = { gone: status("x"), plain: null, broken: "error" as const };
    expect(fetchTargets(list, statuses, repository)).toEqual([]);
  });

  it("treats every workspace as its own repository when the project's root isn't one", () => {
    const list = [workspace("a"), workspace("b")];
    expect(ids(fetchTargets(list, { a: status("x"), b: status("y") }, null))).toEqual(["a", "b"]);
  });
});

describe("reconcileReview", () => {
  const review: Review = { workspaceId: "w", agentId: "a" };
  const set = (...ids: string[]) => new Set(ids);

  it("keeps the same object when everything exists", () => {
    expect(reconcileReview(review, set("w"), set("a"))).toBe(review);
  });

  it("clears a deleted agent, or a deleted workspace and its agent", () => {
    expect(reconcileReview(review, set("w"), set())).toEqual({ workspaceId: "w", agentId: null });
    expect(reconcileReview(review, set(), set("a"))).toEqual({ workspaceId: null, agentId: null });
  });
});
