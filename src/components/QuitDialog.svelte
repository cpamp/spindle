<script lang="ts">
  import type { GitOperation } from "../services/git";
  import type { SessionInfo } from "../services/sessions";

  let {
    sessions,
    operations,
    quitting,
    onConfirm,
    onCancel,
  }: {
    sessions: SessionInfo[];
    operations: GitOperation[];
    quitting: boolean;
    onConfirm: () => void;
    onCancel: () => void;
  } = $props();

  let dialog: HTMLDialogElement;

  $effect(() => {
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} oncancel={(e) => { e.preventDefault(); if (!quitting) onCancel(); }} aria-labelledby="quit-title">
  <h2 id="quit-title">Quit and stop running work?</h2>
  {#if sessions.length}<p>{sessions.length} running {sessions.length === 1 ? "session" : "sessions"}</p>{/if}
  <ul>
    {#each sessions as session (session.id)}
      <li><strong>{session.title}</strong> <span>{session.cwd}</span></li>
    {/each}
  </ul>
  {#if operations.length}
    <p>{operations.length} running Git {operations.length === 1 ? "action" : "actions"}</p>
    <ul>
      {#each operations as operation (operation.id)}
        <li><strong>{operation.action} · {operation.workspaceName}</strong> <span>{operation.path}</span></li>
      {/each}
    </ul>
  {/if}
  <p>Each process and everything it started will be stopped.</p>
  <div class="actions">
    <button onclick={onCancel} disabled={quitting}>Cancel</button>
    <button class="danger" onclick={onConfirm} disabled={quitting}>{quitting ? "Stopping…" : "Stop all and quit"}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(460px, calc(100vw - 32px));
    padding: 16px;
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }
  h2 {
    margin: 0 0 10px;
    font-size: 14px;
  }
  ul {
    margin: 0 0 10px;
    padding-left: 18px;
    max-height: 200px;
    overflow: auto;
  }
  li span {
    color: var(--muted);
  }
  p {
    margin: 0 0 14px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
