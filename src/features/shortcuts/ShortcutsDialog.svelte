<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import { SHORTCUTS } from "./shortcuts";

  let dialog: HTMLDialogElement;
  $effect(() => {
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} aria-labelledby="shortcuts-title" oncancel={(e) => { e.preventDefault(); ui.close(); }}>
  <h2 id="shortcuts-title">Keyboard shortcuts</h2>
  <table>
    <tbody>
      {#each SHORTCUTS as s (s.keys)}
        <tr><td><kbd>{s.keys}</kbd></td><td>{s.action}</td></tr>
      {/each}
    </tbody>
  </table>
  <p class="hint">
    These work while a terminal has focus too: none of them sends anything to the process that another
    key couldn't. Every other key goes to the terminal.
  </p>
  <div class="actions"><button class="primary" onclick={() => ui.close()}>Close</button></div>
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 32px));
    padding: var(--space-4);
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }
  h2 {
    margin: 0 0 var(--space-3);
    font-size: 14px;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  td {
    padding: var(--space-1) var(--space-2) var(--space-1) 0;
    vertical-align: top;
  }
  td:first-child {
    white-space: nowrap;
  }
  kbd {
    padding: 0 var(--space-1);
    font-family: inherit;
    font-size: 12px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 3px;
  }
  .hint {
    margin-top: var(--space-3);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--space-3);
  }
</style>
