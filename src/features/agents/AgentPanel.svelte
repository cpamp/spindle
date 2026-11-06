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

  let {
    agent,
    focused = true,
    dockable = false,
    locked = false,
    lockable = false,
    onToggleLock,
    onClose,
  }: {
    agent: Agent;
    focused?: boolean;
    dockable?: boolean;
    locked?: boolean;
    /** False on the last unlocked pane, which has to stay unlocked. */
    lockable?: boolean;
    /** Absent where locks don't apply: a lone pane, and the Git tab. */
    onToggleLock?: () => void;
    onClose?: () => void;
  } = $props();

  const session = $derived(sessionStore.forAgent(agent.id));
  const live = $derived(session ? isLive(session) : false);
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === agent.workspaceId));
  const options = $derived(startOptions(agent, treeStore.provider(agent.provider), workspace, live));
  const attention = $derived(live ? (session?.attention ?? null) : null);
</script>

<section class="panel" aria-label="Agent {agent.name}">
  <!-- `PaneGrid` handles the drag and menu: only it knows the pane, and the Git tab's panel has neither. -->
  <header class:dockable data-dock-handle={dockable ? "" : undefined}>
    {#if dockable}<span class="grip" title="Drag to dock this pane" aria-hidden="true">⠿</span>{/if}
    <span class="dot {dotState(session)}" aria-hidden="true"></span>
    <strong>{agent.name}</strong>
    <span class="meta" title={workspace?.path}>
      {treeStore.providerName(agent.provider)} · {workspace?.name ?? "?"} · {session ? statusLabel(session.status, session.activity) : "stopped"}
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
    {#if onToggleLock}
      <button
        class="lock"
        class:locked
        disabled={!locked && !lockable}
        title={locked ? "Unlock: let selected agents replace this one" : lockable ? "Lock: keep this agent when another is selected" : "One pane has to stay unlocked to show selected agents"}
        aria-label={locked ? "Unlock pane" : "Lock pane"}
        aria-pressed={locked}
        onclick={onToggleLock}
      >
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
          <rect x="3.5" y="7" width="9" height="6.5" rx="1" />
          <path d={locked ? "M5.5 7V5a2.5 2.5 0 0 1 5 0v2" : "M5.5 7V5a2.5 2.5 0 0 1 4.8-1"} />
        </svg>
      </button>
    {/if}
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
    position: relative;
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
  header.dockable {
    cursor: grab;
    user-select: none;
  }
  /* In the header's left padding, so showing it moves nothing. */
  .grip {
    position: absolute;
    top: 50%;
    left: 1px;
    font-size: 10px;
    line-height: 1;
    color: var(--muted);
    visibility: hidden;
    transform: translateY(-50%);
  }
  header:hover .grip {
    visibility: visible;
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
  .lock {
    display: grid;
    place-items: center;
    width: 22px;
    padding: 0;
    color: var(--muted);
    background: none;
    border-color: transparent;
  }
  .lock svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linecap: round;
  }
  .lock.locked {
    color: var(--accent);
  }
  .lock.locked svg rect {
    fill: currentColor;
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
