<script lang="ts">
  // One pane's agent: what it is, how it can start, and its terminal.
  import type { Agent } from "../../services/agents";
  import { isLive } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import TerminalView from "../../terminal/TerminalView.svelte";
  import type { PaneLock } from "../layout/layout";
  import { lockName } from "../layout/lockName";
  import { attentionLabel, dotState, statusLabel } from "../sessions/status";
  import { level, percent, tokens } from "../sessions/usage";
  import { start, stop } from "./actions";
  import { startOptions } from "./start";

  let {
    agent,
    focused = true,
    dockable = false,
    lock = null,
    lockable = false,
    onToggleLock,
    onClose,
  }: {
    agent: Agent;
    focused?: boolean;
    dockable?: boolean;
    /** What the pane is locked to; null when unlocked. */
    lock?: PaneLock | null;
    /** False on the last unlocked pane, which has to stay unlocked. */
    lockable?: boolean;
    /** Absent where locks don't apply: a lone pane, and the Git tab. Right-click picks the lock's scope. */
    onToggleLock?: () => void;
    onClose?: () => void;
  } = $props();

  const session = $derived(sessionStore.forAgent(agent.id));
  const live = $derived(session ? isLive(session) : false);
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === agent.workspaceId));
  const options = $derived(startOptions(agent, treeStore.provider(agent.provider), workspace, live));
  const attention = $derived(live ? (session?.attention ?? null) : null);
  /** Only Claude Code reports usage; the footer waits with dashes until its first report. */
  const showUsage = $derived(live && session?.provider === "claude_code");
  const usage = $derived(session?.usage ?? null);
  const locked = $derived(lock !== null);
  /** A wider lock than the agent names what it's held to beside the icon. */
  const lockLabel = $derived(lock && lock.scope !== "agent" ? (lockName(treeStore.tree, lock) ?? lock.scope) : null);
  const lockTitle = $derived(
    lock
      ? lock.scope === "agent"
        ? "Locked to this agent. Click to unlock; right-click to lock to its workspace, feature or project"
        : `Locked to ${lock.scope} “${lockLabel}”: only its agents replace this one. Click to unlock; right-click to change`
      : lockable
        ? "Lock: keep this agent when another is selected. Right-click to lock to its workspace, feature or project"
        : "One pane has to stay unlocked to show selected agents",
  );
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
        class:scoped={lockLabel !== null}
        data-lock
        disabled={!locked && !lockable}
        title={lockTitle}
        aria-label={locked ? (lockLabel ? `Unlock pane (locked to ${lock?.scope} ${lockLabel})` : "Unlock pane") : "Lock pane"}
        aria-pressed={locked}
        onclick={onToggleLock}
      >
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
          <rect x="3.5" y="7" width="9" height="6.5" rx="1" />
          <path d={locked ? "M5.5 7V5a2.5 2.5 0 0 1 5 0v2" : "M5.5 7V5a2.5 2.5 0 0 1 4.8-1"} />
        </svg>
        {#if lockLabel}<span class="scope">{lockLabel}</span>{/if}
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
      <!-- Isolated: xterm.js stacks its layers up to z-index 11, which would cover the overlay.
           Inert once stopped, so the dimmed terminal can't take clicks or focus. -->
      <div class="terminal" inert={!live}>
        {#key session.id}
          <TerminalView sessionId={session.id} active={focused && live} />
        {/key}
      </div>
    {/if}
    {#if !live}
      <!-- Over the last session's terminal, dimmed so its final output still shows through. -->
      <div class="launch" class:over={!!session}>
        <button
          class="start primary"
          disabled={!options.canStart}
          title={options.canResume ? `Continue session ${agent.lastProviderSessionId}` : "Start a new session"}
          onclick={() => start(agent.id, options.canResume ? "resume" : "new")}
        >
          <svg viewBox="0 0 24 24" width="40" height="40" aria-hidden="true"><path d="M8 5.5v13l10.5-6.5z" /></svg>
          <span>{options.canResume ? "Resume" : "Start"}</span>
        </button>
        {#if options.canResume}
          <button class="link" onclick={() => start(agent.id, "new")}>Start a new session instead</button>
        {/if}
        <button class="delete" onclick={() => ui.open({ kind: "delete", target: { kind: "agent", agent } })}>Delete agent</button>
      </div>
    {/if}
  </div>
  {#if showUsage}
    {@const context = usage?.contextPercent ?? null}
    <footer>
      <span class="usage {level(context)}" title="Context window: input tokens in use (including cache) out of the model's window">
        <span class="key">Context</span>
        {#if usage?.contextUsed != null && usage.contextSize != null}
          {tokens(usage.contextUsed)} / {tokens(usage.contextSize)}{#if context !== null}&nbsp;({percent(context)}){/if}
        {:else if context !== null}
          {percent(context)}
        {:else}
          —
        {/if}
      </span>
      {#if usage?.fiveHourPercent != null}
        <span class="usage {level(usage.fiveHourPercent)}" title="Plan usage in the rolling 5-hour window">
          <span class="key">5h</span> {percent(usage.fiveHourPercent)}
        </span>
      {/if}
      {#if usage?.sevenDayPercent != null}
        <span class="usage {level(usage.sevenDayPercent)}" title="Plan usage this week">
          <span class="key">Week</span> {percent(usage.sevenDayPercent)}
        </span>
      {/if}
    </footer>
  {/if}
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
  .lock.scoped {
    display: flex;
    gap: 3px;
    width: auto;
    max-width: 140px;
    padding: 0 4px;
  }
  .lock .scope {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
  }
  .lock svg {
    flex: none;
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
    position: relative;
    flex: 1;
    min-height: 0;
  }
  footer {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-4);
    min-height: 22px;
    padding: 2px var(--space-3);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
    background: var(--panel);
    border-top: 1px solid var(--border);
  }
  .usage {
    white-space: nowrap;
  }
  .usage .key {
    color: var(--muted);
  }
  .usage.warn {
    color: var(--warn);
  }
  .usage.critical {
    color: var(--danger);
  }
  .terminal {
    height: 100%;
    isolation: isolate;
  }
  .launch {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-4);
    background: var(--terminal-bg);
  }
  .launch.over {
    background: color-mix(in srgb, var(--terminal-bg) 80%, transparent);
  }
  .start {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    width: 128px;
    height: 128px;
    font-size: 16px;
    font-weight: 600;
    border-radius: 12px;
  }
  .start svg {
    fill: currentColor;
  }
  .link {
    padding: 0;
    font-size: 12px;
    color: var(--accent);
    background: none;
    border: 0;
  }
  .link:hover:not(:disabled) {
    background: none;
    text-decoration: underline;
  }
  .delete {
    padding: 2px var(--space-3);
    font-size: 12px;
    color: var(--danger);
    background: none;
    border-color: var(--danger);
  }
  .delete:hover:not(:disabled) {
    color: var(--on-accent);
    background: var(--danger);
  }
</style>
