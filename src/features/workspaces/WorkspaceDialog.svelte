<script lang="ts">
  import { onMount, untrack } from "svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createWorkspace, updateWorkspace, type Workspace } from "../../services/projects";
  import { projectGit, createWorktree, importWorktree, type Repository } from "../../services/git";
  import { errorMessage } from "../../services/sessions";
  import { settingsStore } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import { treeStore } from "../../state/tree.svelte";

  let { projectId, featureId, workspace }: { projectId: string; featureId: string | null; workspace?: Workspace } =
    $props();
  const initial = untrack(() => workspace);
  const features = $derived(treeStore.tree.features.filter((f) => f.projectId === projectId));
  const project = $derived(treeStore.tree.projects.find((p) => p.id === projectId));
  const hasRoot = untrack(() => treeStore.tree.workspaces.some((w) => w.projectId === projectId && w.kind === "main"));

  let kind = $state<"main" | "plain" | "worktree" | "import">(initial?.kind ?? (hasRoot ? "plain" : "main"));
  let path = $state(initial?.path ?? "");
  let name = $state(initial?.name ?? "");
  let feature = $state(initial ? initial.featureId : untrack(() => featureId));

  let repo = $state<Repository | null>(null);
  let gitError = $state<string | null>(null);
  let checking = $state(true);
  let branch = $state("");
  let existingBranch = $state("");
  let newBranch = $state(true);
  let importPath = $state("");
  const available = $derived(repo?.worktrees.filter((w) => !w.main && !w.bare && !w.missing) ?? []);
  const stale = $derived(repo?.worktrees.filter((w) => w.missing && !w.main && !w.locked) ?? []);
  onMount(() => {
    projectGit(projectId).then((value) => { repo = value; }).catch((e) => { gitError = errorMessage(e); }).finally(() => { checking = false; });
  });

  async function submit() {
    if (initial) {
      await updateWorkspace(initial.id, { name, featureId: feature, path });
    } else if (kind === "worktree") {
      const created = await createWorktree({ projectId, featureId: feature, name: name.trim() || null,
        branch: newBranch ? branch : existingBranch, newBranch, path: path.trim() || null });
      ui.selectWorkspace(created.id);
    } else if (kind === "import") {
      const imported = await importWorktree({ projectId, featureId: feature, name: name.trim() || null, path: importPath });
      ui.selectWorkspace(imported.id);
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
      <label class="check"><input type="radio" bind:group={kind} value="worktree" disabled={!repo} /> Create Git worktree</label>
      <label class="check"><input type="radio" bind:group={kind} value="import" disabled={!repo} /> Import existing Git worktree</label>
    </fieldset>
    {#if checking}<p class="hint">Checking repository…</p>
    {:else if gitError}<p class="error">{gitError}</p>
    {:else if !repo}<p class="hint">Not a Git repository. Git features are disabled.</p>{/if}
    {#if stale.length}
      <button type="button" onclick={() => ui.open({ kind: "prune-worktrees", projectId, paths: stale.map((w) => w.path) })}>Review {stale.length} externally deleted worktree(s)…</button>
    {/if}
  {/if}
  {#if kind === "worktree" && !initial}
    <label class="check"><input type="checkbox" bind:checked={newBranch} /> Create a new branch from the project’s current HEAD</label>
    {#if newBranch}
      <label>Branch<input bind:value={branch} required placeholder="feature/my-change" spellcheck="false" /></label>
    {:else}
      <label>Existing branch<select bind:value={existingBranch} required>
        <option value="" disabled>Choose a local branch</option>
        {#each repo?.branches ?? [] as b (b)}<option value={b} disabled={repo?.worktrees.some((w) => w.branch === b)}>{b}{repo?.worktrees.some((w) => w.branch === b) ? " (checked out)" : ""}</option>{/each}
      </select></label>
    {/if}
    <label>Destination (optional)<input bind:value={path} placeholder="Full path to a new folder" spellcheck="false" /></label>
    <p class="hint">Default: {repo?.defaultLocation} / branch-{(newBranch ? branch : existingBranch).replace(/[^a-zA-Z0-9_-]/g, "-") || "name"}. Existing folders are never overwritten.</p>
  {:else if kind === "import"}
    <label>Existing worktree<select bind:value={importPath} required>
      <option value="" disabled>Choose a worktree</option>
      {#each available as w (w.path)}<option value={w.path}>{w.branch ?? "Detached HEAD"} — {w.path}</option>{/each}
    </select></label>
    <p class="hint">Imports a saved workspace; files stay in place. Already imported folders are refused.</p>
  {:else if kind === "plain"}
    <FolderInput label="Folder" bind:value={path} placeholder={settingsStore.examplePath("scratch")} required />
    {#if initial?.missing}<p class="error">This folder is missing. Choose its new location, or restore it.</p>{/if}
  {:else if initial}
    <label>Folder<input value={path} disabled /></label>
    <p class="hint">{initial.kind === "worktree" ? "Worktree folders are managed by Git. You can rename or regroup this workspace." : "The root workspace follows the project root; edit the project to change it."}</p>
  {/if}
  <label>Name<input bind:value={name} required={!!initial} placeholder={kind === "main" ? "root" : "Folder name"} /></label>
  <label>Feature
    <select bind:value={feature}>
      <option value={null}>None (directly under the project)</option>
      {#each features as f (f.id)}<option value={f.id}>{f.name}</option>{/each}
    </select>
  </label>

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
