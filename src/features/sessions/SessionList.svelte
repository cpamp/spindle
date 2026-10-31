<script lang="ts">
  import { closeSession, errorMessage, stopSession, type SessionInfo } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { statusLabel } from "./status";

  let error = $state<string | null>(null);

  async function run(action: () => Promise<void>) {
    error = null;
    try {
      await action();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  const commandLine = (s: SessionInfo) => [s.program, ...s.args].join(" ");
</script>

<section class="sessions" aria-label="Sessions">
  <h2>Sessions</h2>
  {#if sessionStore.sessions.length === 0}
    <p class="empty">No sessions. Start one above.</p>
  {:else}
    <ul>
      {#each sessionStore.sessions as session (session.id)}
        {@const active = session.id === sessionStore.activeId}
        <li class:active>
          <button
            class="select"
            onclick={() => sessionStore.select(session.id)}
            title={`${commandLine(session)}\n${session.cwd}${session.pid ? `\npid ${session.pid}` : ""}`}
            aria-current={active}
          >
            <span class="dot {session.status.state}" aria-hidden="true"></span>
            <span class="title">{session.title}</span>
            <span class="status">{statusLabel(session.status)}</span>
          </button>
          {#if session.status.state === "running"}
            <button class="icon" title="Stop" aria-label="Stop {session.title}" onclick={() => run(() => stopSession(session.id))}>■</button>
          {/if}
          <button class="icon" title="Close" aria-label="Close {session.title}" onclick={() => run(() => closeSession(session.id))}>✕</button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>

<style>
  h2 {
    margin: 0 0 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    border-radius: 4px;
  }
  li:hover {
    background: var(--hover);
  }
  li.active {
    background: var(--selected);
  }
  .select {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 6px;
    background: none;
    border: 0;
    color: inherit;
    text-align: left;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.running {
    background: var(--ok);
  }
  .dot.stopping {
    background: var(--warn);
  }
  .icon {
    flex: none;
    width: 24px;
    height: 24px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--muted);
    font-size: 11px;
  }
  .icon:hover {
    color: var(--text);
  }
  .empty {
    margin: 0;
    color: var(--muted);
  }
  .error {
    color: var(--danger);
  }
</style>
