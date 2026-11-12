import { describe, expect, it } from "vitest";
import type { Agent } from "../../services/agents";
import type { Tree, Workspace } from "../../services/projects";
import type { Attention, SessionInfo, SessionStatus } from "../../services/sessions";
import { agentOrder, buildTree, plural } from "./tree";

const workspace = (id: string, projectId: string, featureId: string | null): Workspace => ({
  id, projectId, featureId, name: id, path: `C:/${id}`, kind: "plain", branch: null, missing: false,
});
const agent = (id: string, workspaceId: string): Agent => ({
  id, name: id, provider: "custom", workspaceId, executable: "cmd", extraArgs: [], envOverrides: {},
  lastProviderSessionId: null, notificationsEnabled: true,
});
const session = (id: number, agentId: string, status: SessionStatus, attention: Attention | null = null): SessionInfo => ({
  id, agentId, status, title: agentId, providerSessionId: null, provider: "custom", program: "cmd",
  args: [], cwd: "C:/", pid: 1, attention, activity: null, usage: null, startedAtMs: 0,
});
const hook: Attention = { reason: "permission", strength: "hook", message: "Bash", sinceMs: 1 };
const bell: Attention = { reason: "bell", strength: "fallback", message: null, sinceMs: 2 };

const tree: Tree = {
  projects: [{ id: "p1", name: "One", rootPath: "C:/p1", defaultBranch: null }, { id: "p2", name: "Two", rootPath: "C:/p2", defaultBranch: null }],
  features: [{ id: "f1", projectId: "p1", name: "Feature" }],
  workspaces: [workspace("root", "p1", null), workspace("feat", "p1", "f1"), workspace("other", "p2", null)],
  agents: [agent("a1", "root"), agent("a2", "feat"), agent("a3", "feat"), agent("a4", "other")],
};

describe("buildTree", () => {
  it("nests workspaces under their feature or directly under the project", () => {
    const [one, two] = buildTree(tree, []);
    expect(one?.workspaces.map((w) => w.workspace.id)).toEqual(["root"]);
    expect(one?.features[0]?.workspaces.map((w) => w.workspace.id)).toEqual(["feat"]);
    expect(one?.features[0]?.workspaces[0]?.agents.map((a) => a.agent.id)).toEqual(["a2", "a3"]);
    expect(one?.workspaceCount).toBe(2);
    expect(one?.agentCount).toBe(3);
    expect(two?.features).toEqual([]);
    expect(two?.workspaces[0]?.agents[0]?.session).toBeUndefined();
  });

  it("orders agents as the sidebar shows them: features first, then ungrouped workspaces", () => {
    expect(agentOrder(buildTree(tree, []))).toEqual(["a2", "a3", "a1", "a4"]);
  });

  it("rolls running agents up to workspace, feature and project", () => {
    const [one, two] = buildTree(tree, [
      session(1, "a2", { state: "running" }),
      session(2, "a3", { state: "stopping" }),
      session(3, "a1", { state: "exited", code: 0, stopped: false }),
    ]);
    expect(one?.features[0]?.workspaces[0]?.running).toBe(2);
    expect(one?.features[0]?.running).toBe(2);
    expect(one?.workspaces[0]?.running).toBe(0);
    expect(one?.workspaces[0]?.agents[0]?.session?.id).toBe(3);
    expect(one?.running).toBe(2);
    expect(two?.running).toBe(0);
  });

  it("rolls attention up with the strongest signal", () => {
    const running = { state: "running" } as const;
    const [one, two] = buildTree(tree, [
      session(1, "a1", running, bell),
      session(2, "a2", running, hook),
      session(3, "a3", running, bell),
      session(4, "a4", running),
    ]);
    expect(one?.workspaces[0]?.agents[0]?.attention).toEqual(bell);
    expect(one?.workspaces[0]?.attention).toEqual({ count: 1, strength: "fallback" });
    expect(one?.features[0]?.workspaces[0]?.attention).toEqual({ count: 2, strength: "hook" });
    expect(one?.features[0]?.attention).toEqual({ count: 2, strength: "hook" });
    expect(one?.attention).toEqual({ count: 3, strength: "hook" });
    expect(two?.attention).toEqual({ count: 0, strength: null });
  });

  it("ignores attention on sessions that are no longer running", () => {
    const [one] = buildTree(tree, [session(1, "a1", { state: "exited", code: 0, stopped: false }, hook)]);
    expect(one?.workspaces[0]?.agents[0]?.attention).toBeNull();
    expect(one?.attention).toEqual({ count: 0, strength: null });
  });

  it("uses an agent's newest session", () => {
    const [one] = buildTree(tree, [
      session(1, "a1", { state: "exited", code: 1, stopped: false }),
      session(2, "a1", { state: "running" }),
    ]);
    expect(one?.workspaces[0]?.agents[0]?.live).toBe(true);
  });
});

it("pluralizes", () => {
  expect(plural(1, "agent")).toBe("1 agent");
  expect(plural(0, "agent")).toBe("0 agents");
});
