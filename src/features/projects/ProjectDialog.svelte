<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createProject, updateProject, type Project } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";

  let { project }: { project?: Project } = $props();
  const initial = untrack(() => project);
  let name = $state(initial?.name ?? "");
  let rootPath = $state(initial?.rootPath ?? "");
  let addRoot = $state(true);

  async function submit() {
    if (initial) await updateProject(initial.id, { name, rootPath });
    else await createProject({ name, rootPath, addRootWorkspace: addRoot });
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit project" : "New project"} submitLabel={initial ? "Save" : "Create project"} onSubmit={submit}>
  <label>Name<input bind:value={name} required /></label>
  <label>Root folder<input bind:value={rootPath} placeholder="C:\src\my-project" required spellcheck="false" /></label>
  {#if !initial}
    <label class="check"><input type="checkbox" bind:checked={addRoot} /> Add the root folder as a workspace</label>
  {:else}
    <p class="hint">The root workspace follows the root folder.</p>
  {/if}
  <p class="hint">Use an existing folder's full path. Nothing on disk is created or changed.</p>
</FormDialog>
