<script lang="ts">
  import FormDialog from "../../components/FormDialog.svelte";
  import { pruneWorktrees } from "../../services/git";
  import { treeStore } from "../../state/tree.svelte";
  let { projectId, paths }: { projectId: string; paths: string[] } = $props();
  async function submit() { await pruneWorktrees(projectId, paths); await treeStore.refresh(); }
</script>
<FormDialog title="Prune stale worktree registrations" submitLabel="Prune registrations" onSubmit={submit}>
  <p>These worktree folders are missing. Remove their stale Git registrations now? Locked worktrees are kept.</p>
  <ul>{#each paths as path (path)}<li>{path}</li>{/each}</ul>
  <p>Saved workspaces and agents stay visible as missing. Branches are kept. Pruning is never automatic.</p>
</FormDialog>
