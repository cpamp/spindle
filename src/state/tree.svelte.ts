// Saved configuration (projects, repos, features, workspaces, agents) mirrored from the backend.

import { listen } from "@tauri-apps/api/event";
import { listProviders, type ProviderId, type ProviderInfo } from "../services/agents";
import { getTree, type Tree, type Workspace } from "../services/projects";
import type { AgentPlace } from "../features/layout/layout";

class TreeStore {
  tree = $state<Tree>({ projects: [], repos: [], features: [], workspaces: [], agents: [] });
  providers = $state<ProviderInfo[]>([]);
  loaded = $state(false);
  private revision = 0;

  async init(): Promise<void> {
    await listen("agent-session-changed", () => { void this.refresh(); });
    // Organizer MCP created a feature, workspace or agent.
    await listen("tree-changed", () => { void this.refresh(); });
    this.providers = await listProviders();
    await this.refresh();
  }

  /** Re-reads everything, including which workspace folders are missing. */
  async refresh(): Promise<void> {
    const revision = ++this.revision;
    const tree = await getTree();
    if (revision !== this.revision) return;
    this.tree = tree;
    this.loaded = true;
  }

  provider(id: ProviderId): ProviderInfo | undefined {
    return this.providers.find((p) => p.id === id);
  }

  providerName(id: ProviderId): string {
    return this.provider(id)?.displayName ?? id;
  }

  /** The agent's workspace, feature, repo and project, which scoped pane locks compare against. */
  placeOf = (agentId: string): AgentPlace | undefined => {
    const agent = this.tree.agents.find((a) => a.id === agentId);
    const workspace = agent && this.tree.workspaces.find((w) => w.id === agent.workspaceId);
    return workspace && { agent: agentId, workspace: workspace.id, ...this.ancestorsOf(workspace) };
  };

  /** The feature, repo and project a workspace sits in; also the tree nodes to expand to show it. */
  ancestorsOf(workspace: Workspace): { feature: string | null; repo: string | null; project: string | null } {
    const repo = workspace.repoId ? this.tree.repos.find((r) => r.id === workspace.repoId) : undefined;
    const feature = workspace.featureId ? this.tree.features.find((f) => f.id === workspace.featureId) : undefined;
    return { feature: workspace.featureId, repo: workspace.repoId, project: repo?.projectId ?? feature?.projectId ?? null };
  }

  /** Tree node IDs to expand so the workspace shows: its project, then its feature or else its repo. */
  pathTo(workspace: Workspace): string[] {
    const { feature, repo, project } = this.ancestorsOf(workspace);
    return [project, feature ?? repo, workspace.kind === "feature" ? null : workspace.id].filter((id): id is string => id !== null);
  }
}

export const treeStore = new TreeStore();
