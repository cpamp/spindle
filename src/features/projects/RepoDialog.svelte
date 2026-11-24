<script lang="ts">
  import { onMount, untrack } from "svelte";
  import BranchInput from "../../components/BranchInput.svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { repoGit, type Repository } from "../../services/git";
  import { createRepo, updateRepo, type Repo } from "../../services/projects";
  import { settingsStore } from "../../state/settings.svelte";
  import { treeStore } from "../../state/tree.svelte";

  let { repo, projectId = null }: { repo?: Repo; projectId?: string | null } = $props();
  const initial = untrack(() => repo);
  const project = $derived(treeStore.tree.projects.find((p) => p.id === projectId));
  let name = $state(initial?.name ?? "");
  let rootPath = $state(initial?.rootPath ?? "");
  let addRoot = $state(true);
  let defaultBranch = $state(initial?.defaultBranch ?? "");
  let git = $state<Repository | null>(null);
  // A saved branch that has since been deleted stays listed, so saving doesn't silently clear it.
  const branches = $derived.by(() => {
    const names = git?.branches ?? [];
    return initial?.defaultBranch && !names.includes(initial.defaultBranch) ? [initial.defaultBranch, ...names] : names;
  });

  onMount(() => {
    if (initial) repoGit(initial.id).then((value) => { git = value; }).catch(() => {});
  });

  async function submit() {
    if (initial) await updateRepo(initial.id, { name, rootPath, defaultBranch: defaultBranch || null });
    else await createRepo({ name, rootPath, addRootWorkspace: addRoot, projectId: untrack(() => projectId) });
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit repo" : project ? `New repo in ${project.name}` : "New repo"} submitLabel={initial ? "Save" : "Add repo"} onSubmit={submit}>
  <label>Name<input bind:value={name} required /></label>
  <FolderInput label="Root folder" bind:value={rootPath} placeholder={settingsStore.examplePath("my-repo")} required />
  {#if !initial}
    <label class="check"><input type="checkbox" bind:checked={addRoot} /> Add the root folder as a workspace</label>
  {:else}
    <p class="hint">The root workspace follows the root folder. To change its project, drag it in the sidebar or use its menu.</p>
    {#if git}
      <BranchInput label="Default branch for new worktrees" {branches} bind:value={defaultBranch} placeholder="Whichever branch is checked out" />
      {#if defaultBranch && !git.branches.includes(defaultBranch)}
        <p class="hint">This branch no longer exists, so new worktrees start from the checked-out branch.</p>
      {:else}
        <p class="hint">Leave empty to start from whichever branch is checked out.</p>
      {/if}
    {/if}
  {/if}
  <p class="hint">Choose an existing folder. Nothing on disk is created or changed.</p>
</FormDialog>
