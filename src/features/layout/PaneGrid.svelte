<script lang="ts">
  // The main area's panes. Each pane is keyed by its stable ID, so opening or closing another
  // pane doesn't re-create (and re-attach) this one's terminal.
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import AgentPanel from "../agents/AgentPanel.svelte";

  const layout = $derived(ui.layout);
  const count = $derived(layout.panes.length);
  const split = $derived(count > 1);
  const hasAgents = $derived(treeStore.tree.agents.length > 0);
</script>

<div
  class="panes {layout.arrangement}"
  style:--count={count}
  role="group"
  aria-label={split ? `${count} panes` : "Agent"}
>
  {#each layout.panes as pane, index (pane.id)}
    <!-- An agent docked in the review shows there instead: a session has one view. -->
    {@const agent = pane.agentId && pane.agentId !== ui.review?.agentId ? treeStore.tree.agents.find((a) => a.id === pane.agentId) : undefined}
    {@const focused = index === layout.focused && !ui.review}
    <!-- Clicking or tabbing into a pane makes it the target for sidebar selection and shortcuts. -->
    <div
      class="pane"
      class:focused={focused && split}
      onpointerdowncapture={() => ui.focusPane(index)}
      onfocusin={() => ui.focusPane(index)}
      role="none"
    >
      {#if agent}
        {#key agent.id}
          <AgentPanel {agent} {focused} onClose={split ? () => ui.closePane(index) : undefined} />
        {/key}
      {:else}
        <div class="empty">
          {#if split}
            <button class="close" title="Close pane" aria-label="Close pane" onclick={() => ui.closePane(index)}>×</button>
          {/if}
          {#if !treeStore.loaded}
            <p>Loading…</p>
          {:else if hasAgents}
            <p>{split ? (focused ? "Empty pane." : "Empty pane. Click here, then pick an agent.") : "No agent selected."}</p>
            <p class="hint">Click an agent in the sidebar, or press Ctrl+1 … Ctrl+9.</p>
          {:else if !focused}
            <p>Empty pane.</p>
          {:else if treeStore.tree.projects.length === 0}
            <p>No projects yet.</p>
            <p class="hint">Create a project with + in the sidebar, then add an agent to one of its workspaces.</p>
            <button class="primary" onclick={() => ui.open({ kind: "project" })}>New project</button>
          {:else}
            <p>No agents yet.</p>
            <p class="hint">Right-click a workspace in the sidebar and choose New agent… (or press Ctrl+Shift+N).</p>
          {/if}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .panes {
    display: grid;
    gap: 1px;
    height: 100%;
    min-height: 0;
    background: var(--border);
  }
  .panes.columns {
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
  }
  .panes.rows {
    grid-template-rows: repeat(var(--count), minmax(0, 1fr));
  }
  .panes.grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: repeat(2, minmax(0, 1fr));
  }
  .pane {
    position: relative;
    min-width: 0;
    min-height: 0;
    background: var(--terminal-bg);
  }
  /* In a split, the focused pane gets an accent edge (inset, so nothing shifts). */
  .pane.focused::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    height: 100%;
    padding: var(--space-4);
    text-align: center;
    color: var(--muted);
  }
  .empty p {
    margin: 0;
  }
  .empty .hint {
    max-width: 36ch;
  }
  .close {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    width: 22px;
    height: 20px;
    padding: 0;
    line-height: 1;
    color: var(--muted);
    background: none;
    border-color: transparent;
  }
</style>
