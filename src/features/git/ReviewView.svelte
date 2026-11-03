<script lang="ts">
  // The Git tab's main area: a workspace's changes and optionally one of its agents beside them. The
  // grid stays mounted behind this, except the docked agent's terminal, because a session has one
  // view (`PaneGrid`).
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import AgentPanel from "../agents/AgentPanel.svelte";
  import ChangesPane from "./ChangesPane.svelte";
  import type { Review } from "./workspaceList";

  let { review }: { review: Review } = $props();

  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === review.workspaceId));
  const agents = $derived(treeStore.tree.agents.filter((a) => a.workspaceId === review.workspaceId));
  const docked = $derived(agents.find((a) => a.id === review.agentId));

  function toggleAgent(event: MouseEvent) {
    if (docked) {
      ui.dockAgent(null);
    } else if (agents.length === 1) {
      ui.dockAgent(agents[0]!.id);
    } else {
      const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
      ui.menu = { x: rect.left, y: rect.bottom, items: agents.map((agent) => ({ label: agent.name, action: () => ui.dockAgent(agent.id) })) };
    }
  }
</script>

{#snippet agentButton()}
  <button disabled={!agents.length} title={agents.length ? "Show an agent beside the changes" : "No agents in this workspace"} aria-pressed={!!docked} onclick={toggleAgent}>
    {docked ? "Hide agent" : "Show agent"}
  </button>
{/snippet}

<div class="review">
  {#if workspace}
    <div class="content" class:docked={!!docked}>
      {#key workspace.id}
        <ChangesPane {workspace} focused={!docked} actions={agentButton} />
      {/key}
      {#if docked}
        <div class="dock">
          {#key docked.id}
            <AgentPanel agent={docked} onClose={() => ui.dockAgent(null)} />
          {/key}
        </div>
      {/if}
    </div>
  {:else}
    <p class="empty">Select a workspace to review its changes.</p>
  {/if}
</div>

<style>
  .review {
    container-type: size;
    height: 100%;
    min-height: 0;
  }
  .content {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: 1px;
    height: 100%;
    min-height: 0;
    background: var(--border);
  }
  .content.docked {
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
  }
  .dock {
    min-width: 0;
    min-height: 0;
    background: var(--terminal-bg);
  }
  .empty {
    display: grid;
    place-items: center;
    height: 100%;
    margin: 0;
    color: var(--muted);
  }
  /* Beside a terminal, Changes would drop below its 600 px wide layout (`viewMode.ts`): stack them. */
  @container (max-width: 1000px) {
    .content.docked {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 3fr) minmax(0, 2fr);
    }
  }
</style>
