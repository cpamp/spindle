<script lang="ts">
  import { pastedLineCount } from "./paste";

  let {
    text,
    onPaste,
    onPasteJoined,
    onCancel,
  }: {
    text: string;
    onPaste: () => void;
    onPasteJoined: () => void;
    onCancel: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  const lines = $derived(pastedLineCount(text));

  $effect(() => {
    dialog.showModal();
  });
</script>

<dialog bind:this={dialog} oncancel={(e) => { e.preventDefault(); onCancel(); }} aria-labelledby="paste-title" aria-describedby="paste-detail">
  <h2 id="paste-title">Paste {lines} {lines === 1 ? "line" : "lines"}?</h2>
  <p id="paste-detail">
    The program in this terminal hasn't turned on bracketed paste, so each line break is sent as Enter.
    Lines may run or be submitted one at a time.
  </p>
  <pre>{text}</pre>
  <div class="actions">
    <button onclick={onCancel}>Cancel</button>
    <button onclick={onPasteJoined}>Paste as one line</button>
    <button class="primary" onclick={onPaste}>Paste anyway</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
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
  p {
    margin: 0 0 10px;
    color: var(--muted);
  }
  pre {
    max-height: 200px;
    margin: 0 0 14px;
    padding: 8px;
    overflow: auto;
    font-size: 12px;
    white-space: pre;
    background: var(--terminal-bg);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
