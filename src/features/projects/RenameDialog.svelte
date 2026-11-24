<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { agentUpdate, updateAgent } from "../../services/agents";
  import { renameFeature, renameProject, updateRepo, updateWorkspace } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import type { RenameTarget } from "../../state/ui.svelte";

  let { target }: { target: RenameTarget } = $props();
  const t = untrack(() => target);
  const current = (() => {
    switch (t.kind) {
      case "project":
        return t.project;
      case "repo":
        return t.repo;
      case "feature":
        return t.feature;
      case "workspace":
        return t.workspace;
      case "agent":
        return t.agent;
    }
  })();
  let name = $state(current.name);

  async function submit() {
    switch (t.kind) {
      case "project":
        await renameProject(t.project.id, name);
        break;
      case "repo":
        await updateRepo(t.repo.id, { name, rootPath: t.repo.rootPath, defaultBranch: t.repo.defaultBranch });
        break;
      case "feature":
        await renameFeature(t.feature.id, name);
        break;
      case "workspace":
        await updateWorkspace(t.workspace.id, { name, featureId: t.workspace.featureId, path: t.workspace.path });
        break;
      case "agent":
        await updateAgent(t.agent.id, { ...agentUpdate(t.agent), name });
        break;
    }
    await treeStore.refresh();
  }
</script>

<FormDialog title="Rename {t.kind}" submitLabel="Rename" onSubmit={submit}>
  <label>Name<input bind:value={name} required /></label>
  {#if t.kind === "feature"}<p class="hint">The branch and folder keep their names.</p>{/if}
</FormDialog>
