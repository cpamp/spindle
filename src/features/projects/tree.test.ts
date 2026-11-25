import { describe, expect, it } from "vitest";
import type { Agent } from "../../services/agents";
import type { Tree, Workspace, WorkspaceKind } from "../../services/projects";
import type { Attention, SessionInfo, SessionStatus } from "../../services/sessions";
import { agentOrder, buildTree, plural, repoWorkspaces } from "./tree";

const workspace = (id: string, repoId: string | null, featureId: string | null, kind: WorkspaceKind = "plain"): Workspace => ({
  id, repoId, featureId, name: id, path: `C:/${id}`, kind, branch: null, missing: false,
});
const agent = (id: string, workspaceId: string): Agent => ({
  id, name: id, provider: "custom", workspaceId, executable: "cmd", extraArgs: [], envOverrides: {},
  lastProviderSessionId: null, notificationsEnabled: true, organizerMcpEnabled: false, createdByAgentId: null,
});
const session = (id: number, agentId: string, status: SessionStatus, attention: Attention | null = null): SessionInfo => ({
  id, agentId, status, title: agentId, providerSessionId: null, provider: "custom", program: "cmd",
  args: [], cwd: "C:/", pid: 1, attention, activity: null, usage: null, organizer: null, startedAtMs: 0,
});
const hook: Attention = { reason: "permission", strength: "hook", message: "Bash", sinceMs: 1 };
const bell: Attention = { reason: "bell", strength: "fallback", message: null, sinceMs: 2 };
const repo = (id: string, name: string, projectId: string | null) => ({ id, name, projectId, rootPath: `C:/${id}`, defaultBranch: null });

// Project P holds repos "web" and "api" and feature F (folder "ff", with web's "wf" and api's
// "af"). "api" also has "root"; "solo" is a repo outside any project.
const tree: Tree = {
  projects: [{ id: "P", name: "Acme" }],
  repos: [repo("api", "api", "P"), repo("solo", "solo", null), repo("web", "web", "P")],
  features: [{ id: "F", projectId: "P", name: "Checkout", branch: "feature/checkout", folder: "C:/f" }],
  workspaces: [
    workspace("root", "api", null, "main"),
    workspace("af", "api", "F", "worktree"),
    workspace("ff", null, "F", "feature"),
    workspace("wf", "web", "F", "worktree"),
    workspace("s", "solo", null),
  ],
  agents: [agent("a1", "root"), agent("a2", "wf"), agent("a3", "af"), agent("a4", "s"), agent("a5", "ff")],
};

describe("buildTree", () => {
  it("puts feature workspaces under the feature, by repo, and the rest under their repo", () => {
    const { projects, repos } = buildTree(tree, []);
    const [p] = projects;
    const [f] = p?.features ?? [];
    expect(f?.folder?.workspace.id).toBe("ff");
    expect(f?.folder?.agents.map((a) => a.agent.id)).toEqual(["a5"]);
    expect(f?.workspaces.map((w) => [w.repo?.name, w.workspace.id])).toEqual([["api", "af"], ["web", "wf"]]);
    expect(p?.repos.map((r) => [r.repo.id, r.workspaces.map((w) => w.workspace.id)])).toEqual([["api", ["root"]], ["web", []]]);
    expect(repos.map((r) => r.repo.id)).toEqual(["solo"]);
  });

  it("shows a workspace whose feature belongs to another project under its repo", () => {
    const stray: Tree = { ...tree, repos: tree.repos.map((r) => (r.id === "web" ? { ...r, projectId: null } : r)) };
    const { projects, repos } = buildTree(stray, []);
    expect(projects[0]?.features[0]?.workspaces.map((w) => w.workspace.id)).toEqual(["af"]);
    expect(repos.find((r) => r.repo.id === "web")?.workspaces.map((w) => w.workspace.id)).toEqual(["wf"]);
  });

  it("orders agents as the sidebar shows them: features, the project's repos, then other repos", () => {
    expect(agentOrder(buildTree(tree, []))).toEqual(["a5", "a3", "a2", "a1", "a4"]);
  });

  it("rolls running agents and attention up without counting a workspace twice", () => {
    const running: SessionStatus = { state: "running" };
    const sessions = [
      session(1, "a2", running, hook),
      session(2, "a5", running, bell),
      session(3, "a1", running),
      session(4, "a4", { state: "exited", code: 0, stopped: false }, hook),
    ];
    const { projects, repos } = buildTree(tree, sessions);
    const [p] = projects;
    expect(p?.features[0]?.running).toBe(2);
    expect(p?.features[0]?.attention).toEqual({ count: 2, strength: "hook" });
    expect(p?.features[0]?.folder?.attention).toEqual({ count: 1, strength: "fallback" });
    expect(p?.repos[0]?.running).toBe(1);
    expect(p?.running).toBe(3);
    expect(p?.attention.count).toBe(2);
    // An exited session's attention no longer counts.
    expect(repos[0]?.running).toBe(0);
    expect(repos[0]?.attention).toEqual({ count: 0, strength: null });
  });

  it("lists every workspace of a repo for the Git tab", () => {
    expect(repoWorkspaces(tree, [], "api").map((w) => w.workspace.id)).toEqual(["af", "root"]);
  });
});

describe("plural", () => {
  it("adds an s except for one", () => {
    expect(plural(1, "agent")).toBe("1 agent");
    expect(plural(2, "agent")).toBe("2 agents");
  });
});
