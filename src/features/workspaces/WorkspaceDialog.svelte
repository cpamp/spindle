<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createWorkspace, updateWorkspace, type Workspace, type WorkspaceKind } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";

  let { projectId, featureId, workspace }: { projectId: string; featureId: string | null; workspace?: Workspace } =
    $props();
  const initial = untrack(() => workspace);
  const features = $derived(treeStore.tree.features.filter((f) => f.projectId === projectId));
  const project = $derived(treeStore.tree.projects.find((p) => p.id === projectId));
  const hasRoot = untrack(() => treeStore.tree.workspaces.some((w) => w.projectId === projectId && w.kind === "main"));

  let kind = $state<WorkspaceKind>(initial?.kind ?? (hasRoot ? "plain" : "main"));
  let path = $state(initial?.path ?? "");
  let name = $state(initial?.name ?? "");
  let feature = $state(initial ? initial.featureId : untrack(() => featureId));

  async function submit() {
    if (initial) {
      await updateWorkspace(initial.id, { name, featureId: feature, path });
    } else {
      await createWorkspace({
        projectId,
        featureId: feature,
        name: name.trim() || null,
        kind,
        path: kind === "plain" ? path : null,
      });
    }
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit workspace" : "New workspace"} submitLabel={initial ? "Save" : "Create workspace"} onSubmit={submit}>
  {#if !initial}
    <fieldset>
      <legend>Folder</legend>
      <label class="check">
        <input type="radio" bind:group={kind} value="main" disabled={hasRoot} />
        Project root{hasRoot ? " (already added)" : ""}: {project?.rootPath}
      </label>
      <label class="check"><input type="radio" bind:group={kind} value="plain" /> Existing folder</label>
    </fieldset>
  {/if}
  {#if kind === "plain"}
    <label>Folder<input bind:value={path} placeholder="C:\src\scratch" required spellcheck="false" /></label>
    {#if initial?.missing}<p class="error">This folder is missing. Enter its new location, or restore it.</p>{/if}
  {:else if initial}
    <label>Folder<input value={path} disabled /></label>
    <p class="hint">The root workspace follows the project's root folder; edit the project to change it.</p>
  {/if}
  <label>Name<input bind:value={name} required={!!initial} placeholder={kind === "main" ? "root" : "Folder name"} /></label>
  <label>Feature
    <select bind:value={feature}>
      <option value={null}>None (directly under the project)</option>
      {#each features as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
    </select>
  </label>
  <p class="hint">Git worktrees arrive in a later version. Nothing on disk is created or changed.</p>
</FormDialog>

<style>
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  legend {
    padding: 0 4px;
    font-size: 11px;
    color: var(--muted);
  }
</style>
