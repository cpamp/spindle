<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createFeature, renameFeature, type Feature } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";

  let { projectId, feature }: { projectId: string; feature?: Feature } = $props();
  const initial = untrack(() => feature);
  let name = $state(initial?.name ?? "");

  async function submit() {
    if (initial) await renameFeature(initial.id, name);
    else await createFeature({ projectId, name });
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Rename feature" : "New feature"} submitLabel={initial ? "Rename" : "Create feature"} onSubmit={submit}>
  <label>Name<input bind:value={name} required /></label>
  {#if !initial}<p class="hint">A feature groups workspaces inside a project.</p>{/if}
</FormDialog>
