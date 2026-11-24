// Builds the sidebar tree from flat records: Project → (Feature | Repo) → Workspace → Agent, with
// repos outside any project at the top level. A workspace in a feature shows under the feature,
// not its repo, so nothing is listed twice; a feature's own folder holds its feature-level agents.

import type { Agent } from "../../services/agents";
import type { Feature, Project, Repo, Tree, Workspace } from "../../services/projects";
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
interface Rollup {
  running: number;
  attention: AttentionRollup;
}
export interface WorkspaceNode extends Rollup {
  workspace: Workspace;
  /** Undefined for a feature's folder. */
  repo: Repo | undefined;
  agents: AgentNode[];
}
export interface FeatureNode extends Rollup {
  feature: Feature;
  /** Where feature-level agents run. Missing only if the saved data is inconsistent. */
  folder: WorkspaceNode | undefined;
  /** Its repos' workspaces. */
  workspaces: WorkspaceNode[];
}
export interface RepoNode extends Rollup {
  repo: Repo;
  /** Workspaces in none of the project's features, shown directly under the repo. */
  workspaces: WorkspaceNode[];
}
export interface ProjectNode extends Rollup {
  project: Project;
  features: FeatureNode[];
  repos: RepoNode[];
}
export interface TreeNodes {
  projects: ProjectNode[];
  /** Repos outside any project, after the projects. */
  repos: RepoNode[];
}

const NO_ATTENTION: AttentionRollup = { count: 0, strength: null };

function rollUp(nodes: Rollup[]): Rollup {
  return nodes.reduce<Rollup>(
    (total, node) => ({
      running: total.running + node.running,
      attention: {
        count: total.attention.count + node.attention.count,
        strength:
          total.attention.strength === "hook" || node.attention.strength === "hook"
            ? "hook"
            : (total.attention.strength ?? node.attention.strength),
      },
    }),
    { running: 0, attention: NO_ATTENTION },
  );
}

export function buildTree(tree: Tree, sessions: SessionInfo[]): TreeNodes {
  const sessionOf = new Map<string, SessionInfo>();
  for (const s of sessions) if (s.agentId) sessionOf.set(s.agentId, s); // newest wins
  const repoOf = new Map(tree.repos.map((r) => [r.id, r]));
  const featureOf = new Map(tree.features.map((f) => [f.id, f]));

  const workspaceNode = (workspace: Workspace): WorkspaceNode => {
    const agents = tree.agents
      .filter((a) => a.workspaceId === workspace.id)
      .map((agent) => {
        const session = sessionOf.get(agent.id);
        const live = session ? isLive(session) : false;
        return { agent, session, live, attention: live ? (session?.attention ?? null) : null };
      });
    return {
      workspace,
      repo: workspace.repoId ? repoOf.get(workspace.repoId) : undefined,
      agents,
      running: agents.filter((a) => a.live).length,
      attention: {
        count: agents.filter((a) => a.attention).length,
        strength: agents.some((a) => a.attention?.strength === "hook")
          ? "hook"
          : agents.some((a) => a.attention)
            ? "fallback"
            : null,
      },
    };
  };
  const workspaces = tree.workspaces.map(workspaceNode);
  /** The feature a workspace shows under: only one of its repo's project (the backend's rule too). */
  const shownFeature = (node: WorkspaceNode): string | null => {
    const feature = node.workspace.featureId ? featureOf.get(node.workspace.featureId) : undefined;
    if (!feature) return null;
    if (node.workspace.kind === "feature") return feature.id;
    return node.repo?.projectId === feature.projectId ? feature.id : null;
  };

  const repoNode = (repo: Repo): RepoNode => {
    const own = workspaces.filter((w) => w.workspace.repoId === repo.id && shownFeature(w) === null);
    return { repo, workspaces: own, ...rollUp(own) };
  };
  const featureNode = (feature: Feature): FeatureNode => {
    const members = workspaces.filter((w) => shownFeature(w) === feature.id);
    const folder = members.find((w) => w.workspace.kind === "feature");
    return {
      feature,
      folder,
      workspaces: members.filter((w) => w !== folder).sort((a, b) => repoName(a).localeCompare(repoName(b))),
      ...rollUp(members),
    };
  };

  const projects = tree.projects.map((project) => {
    const features = tree.features.filter((f) => f.projectId === project.id).map(featureNode);
    const repos = tree.repos.filter((r) => r.projectId === project.id).map(repoNode);
    return { project, features, repos, ...rollUp([...features, ...repos]) };
  });
  const known = new Set(tree.projects.map((p) => p.id));
  const repos = tree.repos.filter((r) => !r.projectId || !known.has(r.projectId)).map(repoNode);
  return { projects, repos };
}

/** How a feature labels a member workspace: by its repo. */
export const repoName = (node: WorkspaceNode): string => node.repo?.name ?? node.workspace.name;

const agentIds = (nodes: (WorkspaceNode | undefined)[]) => nodes.flatMap((w) => w?.agents.map((a) => a.agent.id) ?? []);
const repoAgents = (repo: RepoNode) => agentIds(repo.workspaces);

/** Agents in sidebar order (what Ctrl+1..9 and Ctrl+Tab step through), collapsed nodes included. */
export function agentOrder(nodes: TreeNodes): string[] {
  return [
    ...nodes.projects.flatMap((p) => [
      ...p.features.flatMap((f) => agentIds([f.folder, ...f.workspaces])),
      ...p.repos.flatMap(repoAgents),
    ]),
    ...nodes.repos.flatMap(repoAgents),
  ];
}

/** Every workspace of a repo, including those shown under features: what the Git tab lists. */
export function repoWorkspaces(tree: Tree, sessions: SessionInfo[], repoId: string): WorkspaceNode[] {
  const nodes = buildTree(tree, sessions);
  const all = [...nodes.projects.flatMap((p) => [...p.features.flatMap((f) => f.workspaces), ...p.repos.flatMap((r) => r.workspaces)]), ...nodes.repos.flatMap((r) => r.workspaces)];
  return all.filter((w) => w.workspace.repoId === repoId);
}

export function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}
