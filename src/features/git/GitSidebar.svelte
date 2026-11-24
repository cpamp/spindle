<script lang="ts">
  // The Git tab's side panel: projects and their repos, each with all its workspaces, which are
  // what's selected. Git works per repo, so a feature's worktrees show under their repos here.
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import { buildTree, repoWorkspaces } from "../projects/tree";
  import GitRepoNode from "./GitRepoNode.svelte";
  import type { Review } from "./workspaceList";

  let { review }: { review: Review } = $props();

  const nodes = $derived(buildTree(treeStore.tree, sessionStore.sessions));
  const workspacesOf = (repoId: string) => repoWorkspaces(treeStore.tree, sessionStore.sessions, repoId);
</script>

<nav aria-label="Git">
  <h2>Repos</h2>
  {#if treeStore.loaded && nodes.projects.length + nodes.repos.length === 0}
    <p class="empty">No repos yet. Add one in the Agents tab.</p>
  {/if}
  <ul>
    {#each nodes.projects as node (node.project.id)}
      {@const open = !ui.collapsed.has(node.project.id)}
      <li>
        <div class="row">
          <button class="node" onclick={() => ui.toggle(node.project.id)} aria-expanded={open}>
            <span class="chevron" class:open aria-hidden="true">▸</span>
            <span class="label">{node.project.name}</span>
          </button>
        </div>
        {#if open}
          <ul>
            {#each node.repos as { repo } (repo.id)}
              <GitRepoNode {repo} nodes={workspacesOf(repo.id)} depth={1} selectedWorkspaceId={review.workspaceId} />
            {:else}
              <li class="placeholder">No repos.</li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
    {#each nodes.repos as { repo } (repo.id)}
      <GitRepoNode {repo} nodes={workspacesOf(repo.id)} depth={0} selectedWorkspaceId={review.workspaceId} />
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
    margin: 0;
    padding: 0;
    list-style: none;
  }
  nav > ul {
    flex: 1;
    min-height: 0;
    padding: 0 0 8px;
    overflow-y: auto;
  }
  .row {
    display: flex;
    align-items: center;
    padding: 0 4px 0 6px;
  }
  .row:hover {
    background: var(--hover);
  }
  .node {
    display: flex;
    flex: 1;
    min-width: 0;
    align-items: center;
    gap: 5px;
    padding: 2px 4px;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 0;
  }
  .node:hover:not(:disabled) {
    background: none;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chevron {
    flex: none;
    width: 12px;
    height: 14px;
    overflow: hidden;
    font-size: 13px;
    line-height: 14px;
    text-align: center;
    color: var(--muted);
    transition: transform 80ms;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .placeholder {
    padding: 2px 4px 2px 38px;
    font-size: 12px;
    color: var(--muted);
  }
</style>
