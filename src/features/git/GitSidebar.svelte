<script lang="ts">
  // The Git tab's side panel: the same tree as the Agents tab, with workspaces as what's selected.
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { buildTree } from "../projects/tree";
  import GitProjectNode from "./GitProjectNode.svelte";
  import type { Review } from "./workspaceList";

  let { review }: { review: Review } = $props();

  const projects = $derived(buildTree(treeStore.tree, sessionStore.sessions));
</script>

<nav aria-label="Git">
  <h2>Projects</h2>
  {#if treeStore.loaded && projects.length === 0}
    <p class="empty">No projects yet. Create one in the Agents tab.</p>
  {/if}
  <ul>
    {#each projects as node (node.project.id)}
      <GitProjectNode {node} selectedWorkspaceId={review.workspaceId} />
    {/each}
  </ul>
</nav>

<style>
  nav {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  h2 {
    flex: none;
    margin: 0;
    padding: 8px 8px 6px 12px;
  }
  .empty {
    margin: 0;
    padding: 8px 12px;
    color: var(--muted);
  }
  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0 0 8px;
    overflow-y: auto;
    list-style: none;
  }
</style>
