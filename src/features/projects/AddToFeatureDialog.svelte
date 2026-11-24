<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { addRepoToFeature, type Feature, type Repo } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";

  let { feature, repo }: { feature: Feature; repo: Repo } = $props();
  const f = untrack(() => feature);
  const r = untrack(() => repo);

  async function submit() {
    const workspace = await addRepoToFeature(f.id, r.id);
    await treeStore.refresh();
    ui.reveal([f.projectId, f.id]);
    ui.selectWorkspace(workspace.id);
  }
</script>

<FormDialog title="Add {r.name} to {f.name}?" submitLabel="Add repo" onSubmit={submit}>
  <p>Uses {r.name}'s worktree on <code>{f.branch}</code> if it has one. Otherwise Git creates one in the feature folder, checking the branch out as it is or creating it from {r.defaultBranch ?? "the checked-out branch"}.</p>
  <p class="hint">Folder: {f.folder}</p>
</FormDialog>

<style>
  p {
    margin: 0;
  }
</style>
