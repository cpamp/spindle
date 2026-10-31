// Builds the sidebar tree (Project → optional Feature → Workspace → Agent) from flat records.

import type { Agent } from "../../services/agents";
import type { Feature, Project, Tree, Workspace } from "../../services/projects";
import { isLive, type SessionInfo } from "../../services/sessions";

export interface AgentNode {
  agent: Agent;
  session: SessionInfo | undefined;
  live: boolean;
}
export interface WorkspaceNode {
  workspace: Workspace;
  agents: AgentNode[];
  running: number;
}
export interface FeatureNode {
  feature: Feature;
  workspaces: WorkspaceNode[];
  running: number;
}
export interface ProjectNode {
  project: Project;
  features: FeatureNode[];
  /** Workspaces with no feature, shown directly under the project. */
  workspaces: WorkspaceNode[];
  running: number;
  /** Totals for delete confirmations. */
  workspaceCount: number;
  agentCount: number;
}

const sum = (nodes: { running: number }[]) => nodes.reduce((n, node) => n + node.running, 0);

export function buildTree(tree: Tree, sessions: SessionInfo[]): ProjectNode[] {
  const sessionOf = new Map<string, SessionInfo>();
  for (const s of sessions) if (s.agentId) sessionOf.set(s.agentId, s); // newest wins
  const workspaceNode = (workspace: Workspace): WorkspaceNode => {
    const agents = tree.agents
      .filter((a) => a.workspaceId === workspace.id)
      .map((agent) => {
        const session = sessionOf.get(agent.id);
        return { agent, session, live: session ? isLive(session) : false };
      });
    return { workspace, agents, running: agents.filter((a) => a.live).length };
  };
  return tree.projects.map((project) => {
    const all = tree.workspaces.filter((w) => w.projectId === project.id).map(workspaceNode);
    const features = tree.features
      .filter((f) => f.projectId === project.id)
      .map((feature) => {
        const workspaces = all.filter((w) => w.workspace.featureId === feature.id);
        return { feature, workspaces, running: sum(workspaces) };
      });
    return {
      project,
      features,
      workspaces: all.filter((w) => w.workspace.featureId === null),
      running: sum(all),
      workspaceCount: all.length,
      agentCount: all.reduce((n, w) => n + w.agents.length, 0),
    };
  });
}

export function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}
