<script lang="ts">
  // Asked before staging something with unsaved edits. Saving first is the default (Enter). Staging
  // without saving throws the edits away; it isn't offered for lines, which were picked in the
  // edited text and don't exist without it.
  let { paths, lines, onSave, onDiscard, onCancel }: {
    paths: string[];
    /** Staging picked lines rather than whole files. */
    lines: boolean;
    onSave: () => void;
    onDiscard: () => void;
    onCancel: () => void;
  } = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let save: HTMLButtonElement;

  $effect(() => {
    dialog.showModal();
    save.focus();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  oncancel={(e) => {
    e.preventDefault();
    onCancel();
  }}
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      onSave();
    }}
  >
    <h2 id="{id}-title">{paths.length === 1 ? "Unsaved edits" : `Unsaved edits in ${paths.length} files`}</h2>
    {#if paths.length === 1}
      <p><code>{paths[0]}</code> has edits that aren't saved. Save them before staging?</p>
    {:else}
      <p>These files have edits that aren't saved. Save them before staging?</p>
      <ul>
        {#each paths as path (path)}<li><code>{path}</code></li>{/each}
      </ul>
    {/if}
    {#if !lines}
      <p class="hint">Staging without saving throws the edits away and stages what's on disk.</p>
    {/if}
    <div class="actions">
      <button type="button" onclick={onCancel}>Cancel</button>
      {#if !lines}
        <button type="button" class="danger" onclick={onDiscard}>Stage without saving</button>
      {/if}
      <button type="submit" class="primary" bind:this={save}>Save and stage</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 32px));
    padding: 16px;
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
  }
  p {
    margin: 0;
  }
  ul {
    max-height: 160px;
    margin: 0;
    padding-left: 18px;
    overflow: auto;
  }
  code {
    overflow-wrap: anywhere;
  }
  .hint {
    font-size: 12px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
