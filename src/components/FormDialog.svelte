<script lang="ts">
  // A modal form: fields come from the caller; this handles submit, busy state, errors and
  // closing. `onSubmit` throws to keep the dialog open with the error shown.
  import type { Snippet } from "svelte";
  import { errorMessage } from "../services/sessions";
  import { ui } from "../state/ui.svelte";

  let {
    title,
    submitLabel,
    danger = false,
    onSubmit,
    children,
  }: {
    title: string;
    submitLabel: string;
    danger?: boolean;
    onSubmit: () => Promise<void>;
    children: Snippet;
  } = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let busy = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    dialog.showModal();
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = null;
    try {
      await onSubmit();
      ui.close();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  oncancel={(e) => {
    e.preventDefault();
    if (!busy) ui.close();
  }}
>
  <form onsubmit={submit}>
    <h2 id="{id}-title">{title}</h2>
    {@render children()}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" onclick={() => ui.close()} disabled={busy}>Cancel</button>
      <button type="submit" class={danger ? "danger" : "primary"} disabled={busy}>{submitLabel}</button>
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
    gap: 10px;
  }
  h2 {
    margin: 0 0 4px;
    font-size: 14px;
    font-weight: 600;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }
</style>
