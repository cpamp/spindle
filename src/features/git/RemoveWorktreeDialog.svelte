<script lang="ts">
  import { onMount } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { previewRemoval, removeWorktree, type RemovalPreview } from "../../services/git";
  import type { Workspace } from "../../services/projects";
  import { errorMessage } from "../../services/sessions";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import ChangedFiles from "./ChangedFiles.svelte";
  let { workspace }: { workspace: Workspace } = $props();
  let preview = $state<RemovalPreview | null>(null);
  let error = $state<string | null>(null);
  let confirmChanges = $state(false);
  let deleteBranch = $state(false);
  let confirmUnmergedBranch = $state(false);
  async function reload() {
    preview = null;
    confirmChanges = false;
    confirmUnmergedBranch = false;
    error = null;
    try { preview = await previewRemoval(workspace.id); } catch (e) { error = errorMessage(e); }
  }
  onMount(() => { void reload(); });
  async function submit() {
    if (!preview) throw new Error(error ?? "Wait for the removal preview.");
    const result = await removeWorktree({ preview, confirmChanges, deleteBranch, confirmUnmergedBranch: deleteBranch && confirmUnmergedBranch });
    await treeStore.refresh();
    if (result.warning) ui.error = result.warning;
  }
</script>
<FormDialog title="Remove worktree from disk" submitLabel="Remove worktree" danger onSubmit={submit}>
  <p>This deletes <strong>{workspace.path}</strong>, its saved workspace and its agents. Stop all agents in this folder first.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <button type="button" onclick={reload}>Reload removal preview</button>
  {#if preview}
    <p>Branch: {preview.worktree.branch ?? "Detached HEAD"}</p>
    {#if preview.status.files.length}
      <p class="error">Uncommitted changes and untracked or ignored files will be permanently deleted.</p>
      <ChangedFiles files={preview.status.files} />
      <label class="check"><input type="checkbox" bind:checked={confirmChanges} required /> I confirm deletion of these changes and files.</label>
    {:else}<p>Working tree clean, including ignored files.</p>{/if}
    {#if preview.worktree.branch}
      <label class="check"><input type="checkbox" bind:checked={deleteBranch} /> Also delete branch {preview.worktree.branch} (only if merged).</label>
      {#if deleteBranch}
        <label class="check"><input type="checkbox" bind:checked={confirmUnmergedBranch} /> I explicitly confirm deleting this branch even if it has unmerged commits.</label>
      {/if}
    {/if}
  {:else if !error}<p>Checking worktree…</p>{/if}
</FormDialog>
