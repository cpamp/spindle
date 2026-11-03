<script lang="ts">
  // One pane's agent: what it is, how it can start, and its terminal.
  import type { Agent } from "../../services/agents";
  import { isLive } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import TerminalView from "../../terminal/TerminalView.svelte";
  import { attentionLabel, dotState, statusLabel } from "../sessions/status";
  import { start, stop } from "./actions";
  import { startOptions } from "./start";

  let { agent, focused = true, onClose }: { agent: Agent; focused?: boolean; onClose?: () => void } = $props();

  const session = $derived(sessionStore.forAgent(agent.id));
  const live = $derived(session ? isLive(session) : false);
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === agent.workspaceId));
  const options = $derived(startOptions(agent, treeStore.provider(agent.provider), workspace, live));
  const attention = $derived(live ? (session?.attention ?? null) : null);
</script>

<section class="panel" aria-label="Agent {agent.name}">
  <header>
    <span class="dot {dotState(session)}" aria-hidden="true"></span>
    <strong>{agent.name}</strong>
    <span class="meta" title={workspace?.path}>
      {treeStore.providerName(agent.provider)} · {workspace?.name ?? "?"} · {session ? statusLabel(session.status) : "stopped"}
    </span>
    {#if attention}
      <span class="attention" class:weak={attention.strength !== "hook"} title={attentionLabel(attention)}>!</span>
    {/if}
    <span class="actions">
    {#if live && session}
      <button disabled={session.status.state === "stopping"} onclick={() => stop(session.id)}>Stop</button>
    {:else}
      {#if options.canResume}
        <button class="primary" onclick={() => start(agent.id, "resume")} title="Continue session {agent.lastProviderSessionId}">Resume</button>
      {/if}
      <button class={options.canResume ? "" : "primary"} disabled={!options.canStart} onclick={() => start(agent.id, "new")}>New session</button>
    {/if}
    {#if !ui.review && workspace}
      {@const reviewed = workspace}
      <button title="Review this workspace's changes" onclick={() => ui.openReview(reviewed)}>Review</button>
    {/if}
    <button onclick={() => ui.open({ kind: "agent", workspaceId: agent.workspaceId, agent })}>Edit</button>
    {#if onClose}
      <button class="close" title="Close pane (the agent keeps running)" aria-label="Close pane" onclick={onClose}>×</button>
    {/if}
    </span>
  </header>
  {#if options.note}<p class="note" class:warn={workspace?.missing}>{options.note}</p>{/if}
  <div class="body">
    {#if session}
      {#key session.id}
        <TerminalView sessionId={session.id} active={focused} />
      {/key}
    {:else}
      <div class="placeholder">
        {#if options.canResume}
          Resume continues the saved conversation; New session starts a fresh one.
        {:else if options.canStart}
          Not running. Start a session to open this agent's terminal.
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-2);
    min-height: 30px;
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  header button {
    flex: none;
    padding: 1px var(--space-3);
  }
  strong {
    font-weight: 600;
    white-space: nowrap;
  }
  /* The description shrinks first; in a narrow pane the buttons wrap below the name. */
  .meta {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }
  .actions {
    display: flex;
    flex: none;
    gap: var(--space-2);
    margin-left: auto;
  }
  .close {
    width: 22px;
    padding: 0;
    color: var(--muted);
    background: none;
    border-color: transparent;
  }
  .note {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: 12px;
    color: var(--muted);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .note.warn {
    color: var(--warn);
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    padding: var(--space-4);
    color: var(--muted);
    text-align: center;
    background: var(--terminal-bg);
  }
</style>
