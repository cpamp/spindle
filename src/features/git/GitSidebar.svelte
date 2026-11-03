<script lang="ts">
  // The Git tab's side panel: a project's workspaces, and network Git for the selected one.
  import { projectGit, workspaceGit, type Repository } from "../../services/git";
  import { gitStore } from "../../state/git.svelte";
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import { coalesce, watchWorkspace } from "./refresh";
  import { workspaceRows, type Review, type WorkspaceStatus } from "./workspaceList";

  let { review }: { review: Review } = $props();

  let statuses = $state<Record<string, WorkspaceStatus>>({});
  let repository = $state<Repository | null>(null);

  const projectId = $derived(review.projectId);
  const workspaces = $derived(treeStore.tree.workspaces.filter((w) => w.projectId === projectId));
  const rows = $derived(
    workspaceRows(workspaces, treeStore.tree.agents, statuses, (id) => sessionStore.forAgent(id)?.status.state === "running"),
  );
  const missing = $derived(repository?.worktrees.filter((w) => w.missing && !w.main && !w.locked) ?? []);
  /** A string, so a tree refresh with the same contents doesn't restart every watcher below. */
  const ids = $derived(workspaces.map((w) => w.id).join("\n"));
  const controls = $derived(gitStore.reviewControls?.workspaceId === review.workspaceId ? gitStore.reviewControls : null);
  const changes = $derived(controls?.changes);

  function chooseProject(id: string) {
    ui.reviewProject(id, treeStore.tree.workspaces.find((w) => w.projectId === id)?.id ?? null);
  }

  $effect(() => {
    const project = projectId;
    repository = null;
    if (!project) return;
    // Late answers from a superseded request are discarded (D34), and all of them after cleanup.
    let stopped = false;
    const versions: Record<string, number> = {};
    let repositoryVersion = 0;
    const loadRepository = coalesce(async () => {
      const version = ++repositoryVersion;
      const result = await projectGit(project).catch(() => null);
      if (!stopped && version === repositoryVersion) repository = result;
    });
    const load = async (id: string) => {
      const version = (versions[id] ?? 0) + 1;
      versions[id] = version;
      const result = await workspaceGit(id).catch(() => "error" as const);
      if (stopped || versions[id] !== version) return;
      statuses[id] = result;
      loadRepository.trigger();
    };
    const stops = (ids ? ids.split("\n") : []).map((id) => {
      void load(id);
      return watchWorkspace(id, () => void load(id));
    });
    return () => {
      stopped = true;
      loadRepository.cancel();
      stops.forEach((stop) => stop());
    };
  });
</script>

<nav class="git-sidebar" aria-label="Git">
  <header>
    <select aria-label="Project" value={projectId} disabled={!treeStore.tree.projects.length} onchange={(e) => chooseProject(e.currentTarget.value)}>
      {#each treeStore.tree.projects as project (project.id)}
        <option value={project.id}>{project.name}</option>
      {:else}
        <option value={null}>No projects yet</option>
      {/each}
    </select>
  </header>
  {#if missing.length && projectId}
    {@const project = projectId}
    <div class="stale">
      <p>{missing.length} externally deleted worktree(s) detected. Saved workspaces are kept.</p>
      <button onclick={() => ui.open({ kind: "prune-worktrees", projectId: project, paths: missing.map((w) => w.path) })}>Review stale worktrees…</button>
    </div>
  {/if}
  <h2>Workspaces</h2>
  <ul>
    {#each rows as row (row.workspace.id)}
      {@const selected = row.workspace.id === review.workspaceId}
      <li class:selected>
        <button class="row" aria-current={selected} title={row.workspace.path} onclick={() => ui.reviewWorkspace(row.workspace.id)}>
          <span class="title">
            {#if row.agents}
              <span class="dot {row.agents}" role="img" aria-label="Agents: {row.agentNames}" title={row.agentNames}></span>
            {/if}
            <span class="name">{row.workspace.name}</span>
          </span>
          <span class="detail">{row.detail}</span>
        </button>
        {#if selected && controls && changes}
          <div class="network" role="group" aria-label="Network Git">
            <button disabled={controls.busy} onclick={() => controls.run("fetch")}>Fetch</button>
            <button disabled={controls.busy || !changes.upstream} title={changes.upstream ? "Pull fast-forward only" : "Set an upstream in a terminal before pulling"} onclick={() => controls.run("pull")}>Pull</button>
            <button disabled={controls.busy || !changes.branch} title={changes.branch ? "Push this branch" : "Check out a branch in a terminal before pushing"} onclick={() => controls.run("push")}>Push</button>
            {#if changes.upstream}<span class="tracking" title={changes.upstream}>↑{changes.ahead ?? "?"} ↓{changes.behind ?? "?"}</span>{/if}
          </div>
        {/if}
      </li>
    {:else}
      <li class="none">{projectId ? "No workspaces in this project." : "Create a project in the Agents tab."}</li>
    {/each}
  </ul>
</nav>

<style>
  .git-sidebar {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  header {
    flex: none;
    padding: var(--space-2);
    border-bottom: 1px solid var(--border);
  }
  select {
    width: 100%;
  }
  .stale {
    flex: none;
    padding: var(--space-2);
    font-size: 12px;
    color: var(--warn);
    border-bottom: 1px solid var(--border);
  }
  .stale p {
    margin: 0 0 var(--space-1);
  }
  h2 {
    flex: none;
    margin: 0;
    padding: var(--space-2) var(--space-2) var(--space-1);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    color: var(--muted);
    text-transform: uppercase;
  }
  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }
  li.selected {
    background: var(--selected);
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 100%;
    padding: var(--space-1) var(--space-2);
    font: inherit;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 0;
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
  }
  .name,
  .detail {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail,
  .tracking,
  .none {
    font-size: 11px;
    color: var(--muted);
  }
  .network {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2) var(--space-2);
  }
  .network button {
    flex: none;
    padding: 1px var(--space-2);
  }
  .tracking {
    margin-left: auto;
    white-space: nowrap;
  }
  .none {
    padding: var(--space-2);
  }
</style>
