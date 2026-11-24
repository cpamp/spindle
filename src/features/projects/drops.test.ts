import { describe, expect, it } from "vitest";
import type { Repo, Tree, Workspace } from "../../services/projects";
import { dropAction } from "./drops";

const repo = (id: string, projectId: string | null): Repo => ({ id, projectId, name: id, rootPath: `C:/${id}`, defaultBranch: null });
const ws = (id: string, repoId: string | null, featureId: string | null): Workspace => ({
  id, repoId, featureId, name: id, path: `C:/${id}`, kind: repoId ? "worktree" : "feature", branch: null, missing: false,
});
const feature = { id: "F", projectId: "P", name: "F", branch: "f", folder: "C:/f" };
const tree: Tree = {
  projects: [{ id: "P", name: "P" }, { id: "Q", name: "Q" }],
  repos: [repo("in", "P"), repo("joined", "P"), repo("out", null)],
  features: [feature],
  workspaces: [ws("ff", null, "F"), ws("j", "joined", "F"), ws("i", "in", null)],
  agents: [],
};
const r = (id: string) => ({ kind: "repo" as const, repo: tree.repos.find((x) => x.id === id) as Repo });
const w = (id: string) => ({ kind: "workspace" as const, workspace: tree.workspaces.find((x) => x.id === id) as Workspace });

describe("dropAction", () => {
  it("moves repos between projects and the top level", () => {
    expect(dropAction(tree, r("out"), "project:P")).toEqual({ kind: "move-repo", repoId: "out", projectId: "P" });
    expect(dropAction(tree, r("in"), "project:P")).toBeNull();
    expect(dropAction(tree, r("in"), "top")).toEqual({ kind: "move-repo", repoId: "in", projectId: null });
    expect(dropAction(tree, r("out"), "top")).toBeNull();
    // On another repo: into that repo's project, or out of one.
    expect(dropAction(tree, r("out"), "repo:in")).toEqual({ kind: "move-repo", repoId: "out", projectId: "P" });
    expect(dropAction(tree, r("in"), "repo:out")).toEqual({ kind: "move-repo", repoId: "in", projectId: null });
    expect(dropAction(tree, r("in"), "repo:in")).toBeNull();
  });

  it("adds a repo to a feature of its own project once", () => {
    expect(dropAction(tree, r("in"), "feature:F")).toEqual({ kind: "add-to-feature", feature, repo: tree.repos[0] });
    expect(dropAction(tree, r("joined"), "feature:F")).toBeNull();
    expect(dropAction(tree, r("out"), "feature:F")).toBeNull();
  });

  it("moves a workspace into a feature, or back under its repo", () => {
    expect(dropAction(tree, w("i"), "feature:F")).toEqual({ kind: "set-feature", workspaceId: "i", featureId: "F" });
    expect(dropAction(tree, w("j"), "feature:F")).toBeNull();
    expect(dropAction(tree, w("j"), "repo:joined")).toEqual({ kind: "set-feature", workspaceId: "j", featureId: null });
    expect(dropAction(tree, w("j"), "repo:in")).toBeNull();
    expect(dropAction(tree, w("ff"), "repo:in")).toBeNull();
    expect(dropAction(tree, w("i"), "project:Q")).toBeNull();
  });
});
