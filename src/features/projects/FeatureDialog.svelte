<script lang="ts">
  // A new feature: one branch across some of a project's repos, each getting a worktree inside the
  // feature's folder, where feature-level agents can see all of them.
  import { onMount, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createFeature, featureBase } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import { branchFor, folderFor } from "./featureNames";

  let { projectId, repoIds = [] }: { projectId: string; repoIds?: string[] } = $props();
  const project = $derived(treeStore.tree.projects.find((p) => p.id === projectId));
  const repos = $derived(treeStore.tree.repos.filter((r) => r.projectId === projectId));

  let name = $state("");
  /** Follows the name until edited. */
  let branch = $state("");
  let branchEdited = $state(false);
  let folder = $state("");
  let base = $state<string | null>(null);
  const chosen = new SvelteSet(untrack(() => repoIds));
  const suggestedBranch = $derived(branchFor(name));

  onMount(() => {
    featureBase().then((value) => { base = value; }).catch(() => {});
  });

  function toggle(id: string, on: boolean) {
    if (on) chosen.add(id);
    else chosen.delete(id);
  }

  async function submit() {
    const { feature, warnings } = await createFeature({
      projectId,
      name,
      branch: branchEdited ? branch : suggestedBranch,
      repoIds: repos.filter((r) => chosen.has(r.id)).map((r) => r.id),
      folder: folder.trim() || null,
    });
    await treeStore.refresh();
    ui.reveal([projectId, feature.id]);
    // The feature exists; a repo that failed can be added again from its menu.
    if (warnings.length) ui.error = `Feature “${feature.name}” was created, but some repos weren't added:\n${warnings.join("\n")}`;
  }
</script>

<FormDialog title={project ? `New feature in ${project.name}` : "New feature"} submitLabel="Create feature" onSubmit={submit}>
  <label>Name<input bind:value={name} required placeholder="Checkout redesign" /></label>
  <label>Branch
    <input
      value={branchEdited ? branch : suggestedBranch}
      oninput={(e) => { branch = e.currentTarget.value; branchEdited = true; }}
      required
      placeholder="feature/checkout-redesign"
      spellcheck="false"
    />
  </label>
  <p class="hint">Checked out in each repo below: as it is where the branch exists, else new from the repo's default branch.</p>
  <fieldset>
    <legend>Repos</legend>
    {#each repos as repo (repo.id)}
      <label class="check"><input type="checkbox" checked={chosen.has(repo.id)} onchange={(e) => toggle(repo.id, e.currentTarget.checked)} /> {repo.name}</label>
    {:else}
      <p class="hint">This project has no repos yet. You can add them to the feature later.</p>
    {/each}
  </fieldset>
  <FolderInput label="Feature folder (optional)" bind:value={folder} placeholder={base ? folderFor(base, name) : "Full path to a new folder"} />
  <p class="hint">Holds a worktree per repo; feature-level agents run here and see them all. Existing files are never overwritten.</p>
</FormDialog>
