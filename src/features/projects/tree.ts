// Builds the sidebar tree (Project → optional Feature → Workspace → Agent) from flat records.

import type { Agent } from "../../services/agents";
import type { Feature, Project, Tree, Workspace } from "../../services/projects";
import { isLive, type Attention, type AttentionStrength, type SessionInfo } from "../../services/sessions";

export interface AgentNode {
  agent: Agent;
  session: SessionInfo | undefined;
  live: boolean;
  attention: Attention | null;
}
/** Agents needing attention below a node; `strength` is the strongest among them. */
export interface AttentionRollup {
  count: number;
  strength: AttentionStrength | null;
}
export interface WorkspaceNode {
  workspace: Workspace;
  agents: AgentNode[];
  running: number;
  attention: AttentionRollup;
}
export interface FeatureNode {
  feature: Feature;
  workspaces: WorkspaceNode[];
  running: number;
  attention: AttentionRollup;
}
export interface ProjectNode {
  project: Project;
  features: FeatureNode[];
  /** Workspaces with no feature, shown directly under the project. */
  workspaces: WorkspaceNode[];
  running: number;
  attention: AttentionRollup;
  /** Totals for delete confirmations. */
  workspaceCount: number;
  agentCount: number;
}

const sum = (nodes: { running: number }[]) => nodes.reduce((n, node) => n + node.running, 0);

const NO_ATTENTION: AttentionRollup = { count: 0, strength: null };

function rollUp(items: { strength: AttentionStrength | null; count: number }[]): AttentionRollup {
  return items.reduce<AttentionRollup>(
    (total, item) => ({
      count: total.count + item.count,
      strength: total.strength === "hook" || item.strength === "hook" ? "hook" : (total.strength ?? item.strength),
    }),
    NO_ATTENTION,
  );
}

const agentRollup = (agents: AgentNode[]) =>
  rollUp(agents.map((a) => ({ count: a.attention ? 1 : 0, strength: a.attention?.strength ?? null })));

export function buildTree(tree: Tree, sessions: SessionInfo[]): ProjectNode[] {
  const sessionOf = new Map<string, SessionInfo>();
  for (const s of sessions) if (s.agentId) sessionOf.set(s.agentId, s); // newest wins
  const workspaceNode = (workspace: Workspace): WorkspaceNode => {
    const agents = tree.agents
      .filter((a) => a.workspaceId === workspace.id)
      .map((agent) => {
        const session = sessionOf.get(agent.id);
        const live = session ? isLive(session) : false;
        return { agent, session, live, attention: live ? (session?.attention ?? null) : null };
      });
    return { workspace, agents, running: agents.filter((a) => a.live).length, attention: agentRollup(agents) };
  };
  return tree.projects.map((project) => {
    const all = tree.workspaces.filter((w) => w.projectId === project.id).map(workspaceNode);
    const features = tree.features
      .filter((f) => f.projectId === project.id)
      .map((feature) => {
        const workspaces = all.filter((w) => w.workspace.featureId === feature.id);
        return { feature, workspaces, running: sum(workspaces), attention: rollUp(workspaces.map((w) => w.attention)) };
      });
    return {
      project,
      features,
      workspaces: all.filter((w) => w.workspace.featureId === null),
      running: sum(all),
      attention: rollUp(all.map((w) => w.attention)),
      workspaceCount: all.length,
      agentCount: all.reduce((n, w) => n + w.agents.length, 0),
    };
  });
}

/** Agents in sidebar order (what Ctrl+1..9 and Ctrl+Tab step through), collapsed nodes included. */
export function agentOrder(projects: ProjectNode[]): string[] {
  const ids = (workspaces: WorkspaceNode[]) => workspaces.flatMap((w) => w.agents.map((a) => a.agent.id));
  return projects.flatMap((p) => [...p.features.flatMap((f) => ids(f.workspaces)), ...ids(p.workspaces)]);
}

export function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}
