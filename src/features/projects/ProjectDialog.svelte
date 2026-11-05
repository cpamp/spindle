<script lang="ts">
  import { onMount, untrack } from "svelte";
  import BranchInput from "../../components/BranchInput.svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { projectGit, type Repository } from "../../services/git";
  import { createProject, updateProject, type Project } from "../../services/projects";
  import { settingsStore } from "../../state/settings.svelte";
  import { treeStore } from "../../state/tree.svelte";

  let { project }: { project?: Project } = $props();
  const initial = untrack(() => project);
  let name = $state(initial?.name ?? "");
  let rootPath = $state(initial?.rootPath ?? "");
  let addRoot = $state(true);
  let defaultBranch = $state(initial?.defaultBranch ?? "");
  let repo = $state<Repository | null>(null);
  // A saved branch that has since been deleted stays listed, so saving doesn't silently clear it.
  const branches = $derived.by(() => {
    const names = repo?.branches ?? [];
    return initial?.defaultBranch && !names.includes(initial.defaultBranch) ? [initial.defaultBranch, ...names] : names;
  });

  onMount(() => {
    if (initial) projectGit(initial.id).then((value) => { repo = value; }).catch(() => {});
  });

  async function submit() {
    if (initial) await updateProject(initial.id, { name, rootPath, defaultBranch: defaultBranch || null });
    else await createProject({ name, rootPath, addRootWorkspace: addRoot });
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit project" : "New project"} submitLabel={initial ? "Save" : "Create project"} onSubmit={submit}>
  <label>Name<input bind:value={name} required /></label>
  <FolderInput label="Root folder" bind:value={rootPath} placeholder={settingsStore.examplePath("my-project")} required />
  {#if !initial}
    <label class="check"><input type="checkbox" bind:checked={addRoot} /> Add the root folder as a workspace</label>
  {:else}
    <p class="hint">The root workspace follows the root folder.</p>
    {#if repo}
      <BranchInput label="Default branch for new worktrees" {branches} bind:value={defaultBranch} placeholder="Whichever branch is checked out" />
      {#if defaultBranch && !repo.branches.includes(defaultBranch)}
        <p class="hint">This branch no longer exists, so new worktrees start from the checked-out branch.</p>
      {:else}
        <p class="hint">Leave empty to start from whichever branch is checked out.</p>
      {/if}
    {/if}
  {/if}
  <p class="hint">Choose an existing folder. Nothing on disk is created or changed.</p>
</FormDialog>
