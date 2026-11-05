<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { agentUpdate, updateAgent } from "../../services/agents";
  import { renameFeature, updateProject, updateWorkspace } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import type { RenameTarget } from "../../state/ui.svelte";

  let { target }: { target: RenameTarget } = $props();
  const t = untrack(() => target);
  const current = t.kind === "project" ? t.project : t.kind === "feature" ? t.feature : t.kind === "workspace" ? t.workspace : t.agent;
  let name = $state(current.name);

  async function submit() {
    switch (t.kind) {
      case "project":
        await updateProject(t.project.id, { name, rootPath: t.project.rootPath, defaultBranch: t.project.defaultBranch });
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
</FormDialog>
