<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { removeAgent } from "../../services/agents";
  import { deleteFeature, deleteProject, deleteRepo, deleteWorkspace } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import type { DeleteTarget } from "../../state/ui.svelte";
  import { plural } from "./tree";

  let { target }: { target: DeleteTarget } = $props();
  const t = untrack(() => target);
  const { tree } = treeStore;

  const agentsIn = (workspaceIds: string[]) => tree.agents.filter((a) => workspaceIds.includes(a.workspaceId));
  /** Workspaces of a feature's own folder: deleting the feature forgets them and their agents. */
  const folderOf = (featureIds: string[]) =>
    tree.workspaces.filter((w) => w.kind === "feature" && w.featureId && featureIds.includes(w.featureId)).map((w) => w.id);
  const folderAgents = (featureIds: string[]) => {
    const count = agentsIn(folderOf(featureIds)).length;
    return count ? ` and forgets ${plural(count, "feature-level agent")}` : "";
  };
  const summary = (() => {
    switch (t.kind) {
      case "project": {
        const repos = tree.repos.filter((r) => r.projectId === t.project.id).length;
        const features = tree.features.filter((f) => f.projectId === t.project.id).map((f) => f.id);
        return {
          name: t.project.name,
          detail: `Removes the project and its ${plural(features.length, "feature")}${folderAgents(features)}. Its ${plural(repos, "repo")} stay, outside any project.`,
        };
      }
      case "repo": {
        const workspaces = tree.workspaces.filter((w) => w.repoId === t.repo.id).map((w) => w.id);
        return {
          name: t.repo.name,
          detail: `Removes the repo, ${plural(workspaces.length, "workspace")} and ${plural(agentsIn(workspaces).length, "agent")} from Agent Organizer, including its workspaces in features.`,
        };
      }
      case "feature": {
        const workspaces = tree.workspaces.filter((w) => w.featureId === t.feature.id && w.kind !== "feature").length;
        return {
          name: t.feature.name,
          detail: `Its ${plural(workspaces, "workspace")} move back under their repos${folderAgents([t.feature.id])}. The folder ${t.feature.folder} stays.`,
        };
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
      case "repo":
        await deleteRepo(t.repo.id);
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
    // Panes showing a deleted agent are emptied by App's tree watcher.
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
