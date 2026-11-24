<script lang="ts">
  import { onMount, untrack } from "svelte";
  import BranchInput from "../../components/BranchInput.svelte";
  import ChoiceTiles, { type Choice } from "../../components/ChoiceTiles.svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createWorkspace, updateWorkspace, type Workspace } from "../../services/projects";
  import { repoGit, createWorktree, importWorktree, type Repository } from "../../services/git";
  import { errorMessage } from "../../services/sessions";
  import { settingsStore } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { baseBranch } from "./baseBranch";

  type FolderKind = "main" | "plain" | "worktree" | "import";

  let { repoId, featureId, workspace }: { repoId: string; featureId: string | null; workspace?: Workspace } =
    $props();
  const initial = untrack(() => workspace);
  const project = $derived(treeStore.tree.repos.find((r) => r.id === repoId));
  /** A repo's workspaces can join features of the repo's project. */
  const features = $derived(treeStore.tree.features.filter((f) => f.projectId === project?.projectId));
  const hasRoot = untrack(() => treeStore.tree.workspaces.some((w) => w.repoId === repoId && w.kind === "main"));

  // A feature's folder is never edited here; it has no repo.
  let kind = $state<FolderKind>(initial && initial.kind !== "feature" ? initial.kind : "worktree");
  let path = $state(initial?.path ?? "");
  let name = $state(initial?.name ?? "");
  let feature = $state(initial ? initial.featureId : untrack(() => featureId));

  let repo = $state<Repository | null>(null);
  let gitError = $state<string | null>(null);
  let checking = $state(true);
  let branch = $state("");
  let existingBranch = $state("");
  /** False checks out `checkoutBranch` as it is, instead of branching from `existingBranch`. */
  let newBranch = $state(true);
  let checkoutBranch = $state("");
  // Git checks a branch out in one worktree at a time, so those already in one aren't offered.
  const checkedOut = $derived(new Set(repo?.worktrees.flatMap((w) => (w.branch && !w.missing ? [w.branch] : [])) ?? []));
  const free = $derived(repo?.branches.filter((b) => !checkedOut.has(b)) ?? []);
  const slugSource = $derived(newBranch ? branch : checkoutBranch);

  /** Switching to "Use this branch" carries the chosen branch over, if Git can check it out here. */
  function useBase() {
    if (!checkoutBranch && free.includes(existingBranch)) checkoutBranch = existingBranch;
  }
  let importPath = $state("");
  const available = $derived(repo?.worktrees.filter((w) => !w.main && !w.bare && !w.missing) ?? []);
  const stale = $derived(repo?.worktrees.filter((w) => w.missing && !w.main && !w.locked) ?? []);
  const noGit = $derived(repo ? undefined : checking ? "Checking repository…" : "Not a Git repository");
  const choices = $derived<Choice<FolderKind>[]>([
    // The default stays enabled during the check: the dialog focuses the first enabled tile as it opens.
    { id: "worktree", label: "New worktree", icon: "M6 3v12M6 15a3 3 0 1 0 0 6 3 3 0 1 0 0-6zM18 9a3 3 0 1 0 0-6 3 3 0 1 0 0 6zM18 9a9 9 0 0 1-9 9", title: noGit ?? "Create a Git worktree", disabled: !repo && !checking },
    { id: "import", label: "Import worktree", icon: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3", title: noGit ?? "Import an existing Git worktree", disabled: !repo },
    { id: "plain", label: "Existing folder", icon: "M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z", title: "Use an existing folder" },
    { id: "main", label: "Repo root", icon: "M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM9 22V12h6v10", title: hasRoot ? "Already added" : project?.rootPath, disabled: hasRoot },
  ]);
  onMount(() => {
    repoGit(repoId).then((value) => {
      repo = value;
      existingBranch = value ? baseBranch(value, project?.defaultBranch) : "";
    }).catch((e) => { gitError = errorMessage(e); }).finally(() => {
      checking = false;
      // Worktrees are the default, but only a repository can offer them.
      if (!repo && !initial && kind === "worktree") kind = hasRoot ? "plain" : "main";
    });
  });

  async function submit() {
    if (initial) {
      await updateWorkspace(initial.id, { name, featureId: feature, path });
    } else if (kind === "worktree") {
      const created = await createWorktree({ repoId, featureId: feature, name: name.trim() || null,
        branch: newBranch ? branch : checkoutBranch, newBranch, baseBranch: newBranch ? existingBranch : undefined,
        path: path.trim() || null });
      ui.selectWorkspace(created.id);
    } else if (kind === "import") {
      const imported = await importWorktree({ repoId, featureId: feature, name: name.trim() || null, path: importPath });
      ui.selectWorkspace(imported.id);
    } else {
      await createWorkspace({
        repoId,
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
    <ChoiceTiles label="Folder" name="folder" {choices} value={kind} onchange={(id) => (kind = id)} />
    {#if checking}<p class="hint">Checking repository…</p>
    {:else if gitError}<p class="error">{gitError}</p>
    {:else if !repo}<p class="hint">Not a Git repository. Git features are disabled.</p>{/if}
    {#if stale.length}
      <button type="button" onclick={() => ui.open({ kind: "prune-worktrees", repoId, paths: stale.map((w) => w.path) })}>Review {stale.length} externally deleted worktree(s)…</button>
    {/if}
  {/if}
  {#if kind === "worktree" && !initial}
    {#if newBranch}
      <BranchInput label="Base branch" branches={repo?.branches ?? []} bind:value={existingBranch} placeholder="Search local branches" required />
    {:else}
      <BranchInput label="Branch" branches={free} bind:value={checkoutBranch} placeholder="Search local branches" required />
    {/if}
    <div class="mode" role="radiogroup" aria-label="Branch">
      <label class="check"><input type="radio" name="branch-mode" value={true} bind:group={newBranch} /> New branch</label>
      <label class="check"><input type="radio" name="branch-mode" value={false} bind:group={newBranch} onchange={useBase} /> Use this branch (no new branch)</label>
    </div>
    {#if newBranch}
      <label>New branch name<input bind:value={branch} required placeholder="feature/my-change" spellcheck="false" /></label>
    {:else}
      <p class="hint">
        {#if repo && !free.length}Every local branch is already checked out in a worktree.
        {:else}Branches already checked out in another worktree aren't listed.{/if}
      </p>
    {/if}
    <label>Destination (optional)<input bind:value={path} placeholder="Full path to a new folder" spellcheck="false" /></label>
    <p class="hint">Default: {repo?.defaultLocation} / branch-{slugSource.replace(/[^a-zA-Z0-9_-]/g, "-") || "name"}. Existing folders are never overwritten.</p>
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
    <p class="hint">{initial.kind === "worktree" ? "Worktree folders are managed by Git. You can rename or regroup this workspace." : "The root workspace follows the repo root; edit the repo to change it."}</p>
  {:else}
    <p class="hint">Uses the repo root: {project?.rootPath}</p>
  {/if}
  <label>Name<input bind:value={name} required={!!initial} placeholder={kind === "main" ? "root" : "Folder name"} /></label>
  {#if features.length || feature}
    <label>Feature
      <select bind:value={feature}>
        <option value={null}>None (directly under the repo)</option>
        {#each features as f (f.id)}<option value={f.id}>{f.name} ({f.branch})</option>{/each}
      </select>
    </label>
  {/if}

</FormDialog>

<style>
  .mode {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
  }
</style>
