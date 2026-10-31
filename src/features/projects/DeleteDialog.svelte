<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { removeAgent } from "../../services/agents";
  import { deleteFeature, deleteProject, deleteWorkspace } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import { ui, type DeleteTarget } from "../../state/ui.svelte";
  import { plural } from "./tree";

  let { target }: { target: DeleteTarget } = $props();
  const t = untrack(() => target);
  const { tree } = treeStore;

  const agentsIn = (workspaceIds: string[]) => tree.agents.filter((a) => workspaceIds.includes(a.workspaceId));
  const summary = (() => {
    switch (t.kind) {
      case "project": {
        const workspaces = tree.workspaces.filter((w) => w.projectId === t.project.id).map((w) => w.id);
        const features = tree.features.filter((f) => f.projectId === t.project.id).length;
        return {
          name: t.project.name,
          detail: `Removes the project, ${plural(features, "feature")}, ${plural(workspaces.length, "workspace")} and ${plural(agentsIn(workspaces).length, "agent")} from Agent Organizer.`,
        };
      }
      case "feature": {
        const workspaces = tree.workspaces.filter((w) => w.featureId === t.feature.id).length;
        return { name: t.feature.name, detail: `Its ${plural(workspaces, "workspace")} move directly under the project.` };
      }
      case "workspace":
        return {
          name: t.workspace.name,
          detail: `Removes the workspace and its ${plural(agentsIn([t.workspace.id]).length, "agent")} from Agent Organizer. The folder ${t.workspace.path} stays.`,
        };
      case "agent":
        return { name: t.agent.name, detail: "Removes the agent's configuration and terminal history." };
    }
  })();

  async function submit() {
    switch (t.kind) {
      case "project":
        await deleteProject(t.project.id);
        break;
      case "feature":
        await deleteFeature(t.feature.id);
        break;
      case "workspace":
        await deleteWorkspace(t.workspace.id);
        break;
      case "agent":
        await removeAgent(t.agent.id);
        break;
    }
    await treeStore.refresh();
    if (ui.selectedAgentId && !treeStore.tree.agents.some((a) => a.id === ui.selectedAgentId)) ui.select(null);
  }
</script>

<FormDialog title="Delete {t.kind} “{summary.name}”?" submitLabel="Delete" danger onSubmit={submit}>
  <p>{summary.detail}</p>
  <p class="hint">Nothing on disk is deleted.</p>
</FormDialog>

<style>
  p {
    margin: 0;
  }
</style>
