<script lang="ts">
  import FormDialog from "../../components/FormDialog.svelte";
  import { createProject } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";

  let name = $state("");

  async function submit() {
    await createProject(name);
    await treeStore.refresh();
  }
</script>

<FormDialog title="New project" submitLabel="Create project" onSubmit={submit}>
  <label>Name<input bind:value={name} required placeholder="Customer, domain or product" /></label>
  <p class="hint">A project groups repos, and its features span them. Drag repos into it, or add new ones from its menu.</p>
</FormDialog>
