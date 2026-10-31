<script lang="ts">
  // The selected agent: what it is, how it can start, and its terminal.
  import type { Agent } from "../../services/agents";
  import { isLive } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import TerminalView from "../../terminal/TerminalView.svelte";
  import { statusLabel } from "../sessions/status";
  import { start, stop } from "./actions";
  import { startOptions } from "./start";

  let { agent }: { agent: Agent } = $props();

  const session = $derived(sessionStore.forAgent(agent.id));
  const live = $derived(session ? isLive(session) : false);
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === agent.workspaceId));
  const options = $derived(startOptions(agent, treeStore.provider(agent.provider), workspace, live));
  const state = $derived(
    session ? (session.status.state === "exited" && session.status.stopped ? "stopped" : session.status.state) : "stopped",
  );
</script>

<section class="panel" aria-label="Agent {agent.name}">
  <header>
    <span class="dot {state}" aria-hidden="true"></span>
    <strong>{agent.name}</strong>
    <span class="meta" title={workspace?.path}>
      {treeStore.providerName(agent.provider)} · {workspace?.name ?? "?"} · {session ? statusLabel(session.status) : "stopped"}
    </span>
    <span class="spacer"></span>
    {#if live && session}
      <button disabled={session.status.state === "stopping"} onclick={() => stop(session.id)}>Stop</button>
    {:else}
      {#if options.canResume}
        <button class="primary" onclick={() => start(agent.id, "resume")} title="Continue session {agent.lastProviderSessionId}">Resume</button>
      {/if}
      <button class={options.canResume ? "" : "primary"} disabled={!options.canStart} onclick={() => start(agent.id, "new")}>New session</button>
    {/if}
    <button onclick={() => ui.open({ kind: "agent", workspaceId: agent.workspaceId, agent })}>Edit</button>
  </header>
  {#if options.note}<p class="note" class:warn={workspace?.missing}>{options.note}</p>{/if}
  {#if ui.error}
    <p class="note error" role="alert">
      {ui.error}
      <button class="dismiss" aria-label="Dismiss" onclick={() => (ui.error = null)}>×</button>
    </p>
  {/if}
  <div class="body">
    {#if session}
      {#key session.id}
        <TerminalView sessionId={session.id} />
      {/key}
    {:else}
      <div class="placeholder">
        {#if options.canResume}
          Resume continues the saved conversation; New session starts a fresh one.
        {:else if options.canStart}
          Start a session to open this agent's terminal.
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
    align-items: center;
    gap: 8px;
    padding: 5px 8px 5px 12px;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  header button {
    padding: 2px 10px;
  }
  strong {
    font-weight: 600;
    white-space: nowrap;
  }
  .meta {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }
  .spacer {
    flex: 1;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 4px 12px;
    font-size: 12px;
    color: var(--muted);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .note.warn {
    color: var(--warn);
  }
  .note.error {
    color: var(--danger);
  }
  .dismiss {
    margin-left: auto;
    padding: 0 6px;
    background: none;
    border: 0;
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    padding: 16px;
    color: var(--muted);
    text-align: center;
    background: var(--terminal-bg);
  }
</style>
