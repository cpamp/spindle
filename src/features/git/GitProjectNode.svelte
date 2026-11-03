<script lang="ts">
  // One project in the Git tab's tree. It only asks Git about its workspaces while expanded, so
  // collapsing a project also stops the status calls it costs on every refresh.
  import { fetch as fetchRemote, projectGit, workspaceGit, type Repository } from "../../services/git";
  import { errorMessage } from "../../services/sessions";
  import { gitStore } from "../../state/git.svelte";
  import { ui } from "../../state/ui.svelte";
  import type { ProjectNode, WorkspaceNode } from "../projects/tree";
  import { coalesce, refreshWorkspace, watchWorkspace } from "./refresh";
  import { fetchTargets, workspaceDetail, type WorkspaceStatus } from "./workspaceList";

  let { node, selectedWorkspaceId }: { node: ProjectNode; selectedWorkspaceId: string | null } = $props();

  let statuses = $state<Record<string, WorkspaceStatus>>({});
  let repository = $state<Repository | null>(null);
  let fetching = $state(false);

  const projectId = $derived(node.project.id);
  const open = $derived(!ui.collapsed.has(projectId));
  const hasChildren = $derived(node.features.length + node.workspaces.length > 0);
  const workspaces = $derived([...node.features.flatMap((f) => f.workspaces), ...node.workspaces].map((w) => w.workspace));
  /** A string, so a tree refresh with the same contents doesn't restart every watcher below. */
  const ids = $derived(open ? workspaces.map((w) => w.id).join("\n") : "");
  const targets = $derived(fetchTargets(workspaces, statuses, repository));
  const missing = $derived(repository?.worktrees.filter((w) => w.missing && !w.main && !w.locked) ?? []);
  const fetchBusy = $derived(fetching || gitStore.operations.some((op) => workspaces.some((w) => w.id === op.workspaceId)));
  const controls = $derived(gitStore.reviewControls?.workspaceId === selectedWorkspaceId ? gitStore.reviewControls : null);

  async function fetchProject() {
    fetching = true;
    const failures: string[] = [];
    for (const target of targets) {
      await fetchRemote(target.id).catch((e: unknown) => failures.push(`${target.name}: ${errorMessage(e)}`));
    }
    fetching = false;
    // Worktrees share what was fetched, so the ones not fetched in have new ahead and behind counts too.
    for (const workspace of workspaces) refreshWorkspace(workspace.id);
    if (failures.length) ui.error = failures.join("\n");
  }

  $effect(() => {
    if (!ids) return;
    const project = projectId;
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
    const stops = ids.split("\n").map((id) => {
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

{#snippet toggle(id: string, hasContent: boolean)}
  <span class="chevron" class:open={!ui.collapsed.has(id)} class:empty={!hasContent} aria-hidden="true">▸</span>
{/snippet}

{#snippet icon(path: string)}
  <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d={path} /></svg>
{/snippet}

{#snippet workspaceRow({ workspace, agents, running }: WorkspaceNode, depth: number)}
  {@const selected = workspace.id === selectedWorkspaceId}
  {@const changes = selected ? controls?.changes : null}
  <li>
    <div class="row" class:selected style:--depth={depth}>
      <button class="node" aria-current={selected} title={workspace.path} onclick={() => ui.reviewWorkspace(workspace.id)}>
        <span class="chevron empty" aria-hidden="true">▸</span>
        <span class="text">
          <span class="line">
            <span class="icon" aria-hidden="true">{workspace.kind === "main" ? "⌂" : "▫"}</span>
            <span class="label" class:missing={workspace.missing}>{workspace.name}</span>
            {#if agents.length}
              {@const names = agents.map((a) => a.agent.name).join(", ")}
              <span class="dot {running ? 'running' : ''}" role="img" aria-label="Agents: {names}" title={names}></span>
            {/if}
          </span>
          <span class="detail">{workspaceDetail(statuses[workspace.id])}</span>
        </span>
      </button>
      {#if controls && changes}
        <span class="actions" role="group" aria-label="Network Git">
          <button class="icon-button" disabled={controls.busy || !changes.upstream} title={changes.upstream ? "Pull fast-forward only" : "Set an upstream in a terminal before pulling"} aria-label="Pull" onclick={() => controls.run("pull")}>{@render icon("M8 2v10M4 8l4 4 4-4")}</button>
          <button class="icon-button" disabled={controls.busy || !changes.branch} title={changes.branch ? "Push this branch" : "Check out a branch in a terminal before pushing"} aria-label="Push" onclick={() => controls.run("push")}>{@render icon("M8 14V4M4 8l4-4 4 4")}</button>
        </span>
      {/if}
    </div>
  </li>
{/snippet}

<li>
  <div class="row project" style:--depth={0}>
    <button class="node" onclick={() => ui.toggle(projectId)} title={node.project.rootPath} aria-expanded={open}>
      {@render toggle(projectId, hasChildren)}
      <span class="label">{node.project.name}</span>
    </button>
    {#if open}
      <span class="actions">
        {#if missing.length}
          <button class="icon-button warn" title="{missing.length} externally deleted worktree(s) detected. Saved workspaces are kept. Review stale worktrees…" aria-label="Review stale worktrees" onclick={() => ui.open({ kind: "prune-worktrees", projectId, paths: missing.map((w) => w.path) })}>{@render icon("M8 2l6.5 12h-13zM8 6.5v3.5M8 12v.5")}</button>
        {/if}
        {#if targets.length}
          <button class="icon-button" disabled={fetchBusy} title={fetching ? "Fetching…" : "Fetch this project"} aria-label="Fetch this project" onclick={() => void fetchProject()}>{@render icon("M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.5 1.5v3h-3")}</button>
        {/if}
      </span>
    {/if}
  </div>
  {#if open}
    <ul>
      {#each node.features as featureNode (featureNode.feature.id)}
        {@const { feature } = featureNode}
        <li>
          <div class="row" style:--depth={1}>
            <button class="node" onclick={() => ui.toggle(feature.id)} aria-expanded={!ui.collapsed.has(feature.id)}>
              {@render toggle(feature.id, featureNode.workspaces.length > 0)}
              <span class="icon" aria-hidden="true">◇</span>
              <span class="label">{feature.name}</span>
            </button>
          </div>
          {#if !ui.collapsed.has(feature.id)}
            <ul>
              {#each featureNode.workspaces as workspaceNode (workspaceNode.workspace.id)}
                {@render workspaceRow(workspaceNode, 2)}
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
      {#each node.workspaces as workspaceNode (workspaceNode.workspace.id)}
        {@render workspaceRow(workspaceNode, 1)}
      {/each}
      {#if !hasChildren}
        <li class="row placeholder" style:--depth={1}>No workspaces.</li>
      {/if}
    </ul>
  {/if}
</li>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    padding-left: calc(6px + var(--depth) * 14px);
    padding-right: 4px;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.selected {
    background: var(--selected);
  }
  .row.placeholder {
    padding-top: 2px;
    padding-bottom: 2px;
    padding-left: calc(24px + var(--depth) * 14px);
    font-size: 12px;
    color: var(--muted);
  }
  .row.placeholder:hover {
    background: none;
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
  .project .label {
    font-weight: 600;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label.missing {
    color: var(--muted);
    text-decoration: line-through;
  }
  .detail {
    display: block;
    overflow: hidden;
    font-size: 11px;
    color: var(--muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chevron {
    flex: none;
    width: 12px;
    /* Fixed box: a fallback font's glyph metrics must not change the row height. */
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
  .chevron.empty {
    visibility: hidden;
  }
  .icon {
    flex: none;
    width: 12px;
    color: var(--muted);
    text-align: center;
  }
  .actions {
    display: flex;
    flex: none;
    gap: 2px;
  }
  .icon-button {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    background: none;
    border-color: transparent;
  }
  .icon-button.warn {
    color: var(--warn);
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
