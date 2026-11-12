// Saved configuration (projects, features, workspaces, agents) mirrored from the backend.

import { listen } from "@tauri-apps/api/event";
import { listProviders, type ProviderId, type ProviderInfo } from "../services/agents";
import { getTree, type Tree } from "../services/projects";
import type { AgentPlace } from "../features/layout/layout";

class TreeStore {
  tree = $state<Tree>({ projects: [], features: [], workspaces: [], agents: [] });
  providers = $state<ProviderInfo[]>([]);
  loaded = $state(false);
  private revision = 0;

  async init(): Promise<void> {
    await listen("agent-session-changed", () => { void this.refresh(); });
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

  /** The agent's workspace, feature and project, which scoped pane locks compare against. */
  placeOf = (agentId: string): AgentPlace | undefined => {
    const agent = this.tree.agents.find((a) => a.id === agentId);
    const workspace = agent && this.tree.workspaces.find((w) => w.id === agent.workspaceId);
    return workspace && { agent: agentId, workspace: workspace.id, feature: workspace.featureId, project: workspace.projectId };
  };
}

export const treeStore = new TreeStore();
