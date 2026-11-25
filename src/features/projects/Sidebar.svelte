<script lang="ts">
  // Project → (Feature | Repo) → Workspace → Agent, with repos outside any project at the end.
  // Right-click (or the ⋯ button) opens a node's menu; repos and workspaces drag between groups.
  import StatusMark from "../../components/StatusMark.svelte";
  import { sessionStore } from "../../state/sessions.svelte";
  import { openRepoFolder, openRepoShell, openWorkspaceFolder, openWorkspaceShell, setRepoProject, setWorkspaceFeature, type Feature, type Repo, type Workspace } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import { settingsStore } from "../../state/settings.svelte";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import { start, stop } from "../agents/actions";
  import { startOptions } from "../agents/start";
  import { dockDrag } from "../layout/dockDrag.svelte";
  import { MAX_PANES } from "../layout/layout";
  import { dropAction } from "./drops";
  import { treeDrag, type DropKey, type TreeDragSource } from "./treeDrag.svelte";
  import {
    agentOrder,
    buildTree,
    plural,
    repoName,
    repoWorkspaces,
    type AgentNode,
    type AttentionRollup,
    type FeatureNode,
    type ProjectNode,
    type RepoNode,
    type WorkspaceNode,
  } from "./tree";

  const nodes = $derived(buildTree(treeStore.tree, sessionStore.sessions));
  const empty = $derived(nodes.projects.length + nodes.repos.length === 0);
  /** Position for the Ctrl+1..9 hint. */
  const shortcutIndex = $derived(new Map(agentOrder(nodes).map((id, i) => [id, i])));
  /** Agents visible in a pane other than the focused one. */
  const inOtherPane = $derived(
    new Set(ui.layout.panes.filter((_, i) => i !== ui.layout.focused).flatMap((p) => (p.agentId ? [p.agentId] : []))),
  );
  const dropTarget = $derived(treeDrag.target);

  function agentTitle(name: string, id: string): string {
    const index = shortcutIndex.get(id);
    return index !== undefined && index < 9 ? `${name} (Ctrl+${index + 1})` : name;
  }

  function openMenu(event: MouseEvent, items: MenuItem[]) {
    event.preventDefault();
    event.stopPropagation();
    // Keyboard-opened menus (context-menu key) report no pointer position.
    const anchor = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const keyboard = event.clientX === 0 && event.clientY === 0;
    ui.menu = {
      x: keyboard || event.type === "click" ? anchor.left : event.clientX,
      y: keyboard || event.type === "click" ? anchor.bottom : event.clientY,
      items,
    };
  }

  const stopReason = "Stop its running agents first";

  /** The "Open" section shared by agents, workspaces and repos: the folder, a terminal and (Windows) PowerShell. */
  function openItems(
    path: string,
    missing: boolean,
    folder: () => Promise<void>,
    shell: (kind: "terminal" | "powershell") => Promise<void>,
  ): MenuItem[] {
    const item = (label: string, action: () => Promise<void>): MenuItem => ({
      label,
      disabled: missing,
      title: missing ? `${path} no longer exists` : path,
      action: () => ui.run(action),
    });
    return [
      item("Open folder", folder),
      item("Open terminal", () => shell("terminal")),
      ...(settingsStore.platform.os === "windows" ? [item("Open PowerShell", () => shell("powershell"))] : []),
    ];
  }

  const workspaceOpenItems = (workspace: Workspace) =>
    openItems(workspace.path, workspace.missing, () => openWorkspaceFolder(workspace.id), (kind) => openWorkspaceShell(workspace.id, kind));

  function addMenu(): MenuItem[] {
    return [
      { label: "New project…", action: () => ui.open({ kind: "project" }) },
      { label: "New repo…", action: () => ui.open({ kind: "repo", projectId: null }) },
    ];
  }

  function projectMenu({ project, features }: ProjectNode): MenuItem[] {
    const folderRunning = features.reduce((n, f) => n + (f.folder?.running ?? 0), 0);
    return [
      { label: "New repo…", action: () => ui.open({ kind: "repo", projectId: project.id }) },
      { label: "New feature…", action: () => ui.open({ kind: "feature", projectId: project.id }) },
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "project", project } }) },
      "separator",
      {
        label: "Delete project…",
        danger: true,
        disabled: folderRunning > 0,
        title: folderRunning > 0 ? "Stop the agents in its feature folders first" : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "project", project } }),
      },
    ];
  }

  /** The project's repos with no workspace in the feature yet. */
  function reposOutside(feature: Feature): Repo[] {
    return treeStore.tree.repos.filter(
      (r) => r.projectId === feature.projectId && !treeStore.tree.workspaces.some((w) => w.repoId === r.id && w.featureId === feature.id),
    );
  }

  function featureMenu({ feature, folder }: FeatureNode): MenuItem[] {
    const add = reposOutside(feature).map((repo) => ({
      label: `Add ${repo.name}…`,
      action: () => ui.open({ kind: "add-to-feature", feature, repo }),
    }));
    return [
      ...(folder ? [{ label: "New agent…", action: () => ui.open({ kind: "agent", workspaceId: folder.workspace.id }) }] : []),
      ...(add.length ? ["separator" as const, ...add] : []),
      ...(folder ? ["separator" as const, ...workspaceOpenItems(folder.workspace)] : []),
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "feature", feature } }) },
      "separator",
      {
        label: "Delete feature…",
        danger: true,
        disabled: (folder?.running ?? 0) > 0,
        title: folder?.running ? "Stop the agents in its folder first" : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "feature", feature } }),
      },
    ];
  }

  /** The links in an empty feature: a feature-level agent, or a repo to work in. */
  function featureLinks(feature: Feature, folder: Workspace | undefined): [string, (event: MouseEvent) => void][] {
    const outside = reposOutside(feature);
    return [
      ...(folder ? [["New agent…", () => ui.open({ kind: "agent", workspaceId: folder.id })] as [string, () => void]] : []),
      ...(outside.length
        ? [["Add a repo…", (e: MouseEvent) => openMenu(e, outside.map((repo) => ({ label: repo.name, action: () => ui.open({ kind: "add-to-feature", feature, repo }) })))] as [string, (e: MouseEvent) => void]]
        : []),
    ];
  }

  const PROVIDER_TAG: Record<string, string> = { claude_code: "claude", codex: "codex", cursor: "cursor", custom: "custom" };

  function repoMenu({ repo }: RepoNode): MenuItem[] {
    const { tree } = treeStore;
    const running = repoWorkspaces(tree, sessionStore.sessions, repo.id).reduce((n, w) => n + w.running, 0);
    const features = tree.features.filter((f) => f.projectId === repo.projectId && reposOutside(f).some((r) => r.id === repo.id));
    const projects = tree.projects.filter((p) => p.id !== repo.projectId);
    return [
      { label: "New workspace…", action: () => ui.open({ kind: "workspace", repoId: repo.id, featureId: null }) },
      ...(repo.projectId ? [{ label: "New feature with this repo…", action: () => ui.open({ kind: "feature", projectId: repo.projectId ?? "", repoIds: [repo.id] }) }] : []),
      ...features.map((feature) => ({ label: `Add to ${feature.name}…`, action: () => ui.open({ kind: "add-to-feature", feature, repo }) })),
      "separator",
      ...openItems(repo.rootPath, false, () => openRepoFolder(repo.id), (kind) => openRepoShell(repo.id, kind)),
      "separator",
      ...projects.map((p) => ({ label: `Move to ${p.name}`, action: () => ui.run(() => moveRepo(repo.id, p.id)) })),
      ...(repo.projectId ? [{ label: "Remove from project", action: () => ui.run(() => moveRepo(repo.id, null)) }] : []),
      ...(projects.length || repo.projectId ? ["separator" as const] : []),
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "repo", repo } }) },
      { label: "Edit repo…", action: () => ui.open({ kind: "repo", repo }) },
      "separator",
      {
        label: "Delete repo…",
        danger: true,
        disabled: running > 0,
        title: running > 0 ? stopReason : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "repo", repo } }),
      },
    ];
  }

  function workspaceMenu({ workspace, running }: WorkspaceNode): MenuItem[] {
    return [
      { label: "New agent…", action: () => ui.open({ kind: "agent", workspaceId: workspace.id }) },
      { label: "Review changes", action: () => ui.openReview(workspace) },
      "separator",
      ...workspaceOpenItems(workspace),
      "separator",
      ...(workspace.featureId ? [{ label: "Remove from feature", action: () => ui.run(() => moveWorkspace(workspace.id, null)) }] : []),
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "workspace", workspace } }) },
      {
        label: "Edit workspace…",
        action: () => ui.open({ kind: "workspace", repoId: workspace.repoId ?? "", featureId: workspace.featureId, workspace }),
      },
      ...(workspace.kind === "worktree" ? [{ label: "Remove worktree from disk…", danger: true, disabled: running > 0 || workspace.missing, action: () => ui.open({ kind: "remove-worktree", workspace }) }] : []),
      { label: "Check folder again", action: () => ui.run(() => treeStore.refresh()) },
      "separator",
      {
        label: "Forget workspace…",
        danger: true,
        disabled: running > 0,
        title: running > 0 ? stopReason : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "workspace", workspace } }),
      },
    ];
  }

  function agentMenu({ agent, session, live }: AgentNode, workspace: Workspace): MenuItem[] {
    const options = startOptions(agent, treeStore.provider(agent.provider), workspace, live);
    const lifecycle: MenuItem[] = live
      ? [
          {
            label: "Stop",
            disabled: session?.status.state === "stopping",
            action: () => session && void stop(session.id),
          },
        ]
      : [
          ...(options.canResume ? [{ label: "Resume session", action: () => void start(agent.id, "resume") }] : []),
          { label: "New session", disabled: !options.canStart, title: options.note ?? undefined, action: () => void start(agent.id, "new") },
        ];
    const shown = ui.layout.panes.some((p) => p.agentId === agent.id);
    const full = !shown && ui.layout.panes.length >= MAX_PANES;
    const fullReason = full ? `A view holds ${MAX_PANES} panes` : undefined;
    return [
      ...lifecycle,
      "separator",
      { label: "Open to the right", disabled: full, title: fullReason, action: () => ui.openBeside(agent.id, "right") },
      { label: "Open below", disabled: full, title: fullReason, action: () => ui.openBeside(agent.id, "bottom") },
      "separator",
      ...workspaceOpenItems(workspace),
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "agent", agent } }) },
      { label: "Edit agent…", action: () => ui.open({ kind: "agent", workspaceId: agent.workspaceId, agent }) },
      "separator",
      {
        label: "Delete agent…",
        danger: true,
        disabled: live,
        title: live ? "Stop the agent first" : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "agent", agent } }),
      },
    ];
  }

  async function moveRepo(repoId: string, projectId: string | null) {
    await setRepoProject(repoId, projectId);
    await treeStore.refresh();
    if (projectId) ui.reveal([projectId]);
  }

  async function moveWorkspace(workspaceId: string, featureId: string | null) {
    await setWorkspaceFeature(workspaceId, featureId);
    await treeStore.refresh();
  }

  const accepts = (source: TreeDragSource, key: DropKey) => dropAction(treeStore.tree, source, key) !== null;

  function drop(source: TreeDragSource, key: DropKey) {
    const action = dropAction(treeStore.tree, source, key);
    if (!action) return;
    switch (action.kind) {
      case "move-repo":
        void ui.run(() => moveRepo(action.repoId, action.projectId));
        break;
      case "add-to-feature":
        ui.open({ kind: "add-to-feature", feature: action.feature, repo: action.repo });
        break;
      case "set-feature":
        void ui.run(() => moveWorkspace(action.workspaceId, action.featureId));
        break;
    }
  }

  function dragRepo(event: PointerEvent, repo: Repo) {
    treeDrag.begin(event, { kind: "repo", repo }, repo.name, accepts, drop);
  }

  function dragWorkspace(event: PointerEvent, workspace: Workspace, label: string) {
    if (workspace.kind !== "feature") treeDrag.begin(event, { kind: "workspace", workspace }, label, accepts, drop);
  }
</script>

<!-- Always visible: every node has children, if only a "No …" placeholder, so rows at a depth line up. -->
{#snippet toggle(id: string)}
  <span class="chevron" class:open={!ui.collapsed.has(id)} aria-hidden="true">▸</span>
{/snippet}

{#snippet more(items: () => MenuItem[], label: string)}
  <button class="more" title="Actions" aria-label="Actions for {label}" onclick={(e) => openMenu(e, items())}>⋯</button>
{/snippet}

{#snippet glyph(path: string)}
  <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d={path} /></svg>
{/snippet}

{#snippet runningBadge(count: number, id: string)}
  {#if count > 0 && ui.collapsed.has(id)}<span class="badge" title="{plural(count, 'running agent')}">{count}</span>{/if}
{/snippet}

<!-- Solid for confirmed provider events, hollow when only fallback signals (bell, quiet) fired. -->
{#snippet attentionBadge(rollup: AttentionRollup)}
  {#if rollup.count > 0}
    <span
      class="attention"
      class:weak={rollup.strength !== "hook"}
      title="{plural(rollup.count, 'agent')} need{rollup.count === 1 ? 's' : ''} attention{rollup.strength === 'hook' ? '' : ' (possibly)'}"
    >{rollup.count}</span>
  {/if}
{/snippet}

{#snippet placeholder(depth: number, text: string, links: [string, (event: MouseEvent) => void][])}
  <li class="row placeholder" style:--depth={depth}>
    <span class="chevron empty" aria-hidden="true">▸</span>
    {text}
    {#each links as [label, action], i (label)}{#if i > 0}<span aria-hidden="true">·</span>{/if}<button class="link" onclick={action}>{label}</button>{/each}
  </li>
{/snippet}

{#snippet agentRow(agentNode: AgentNode, workspace: Workspace, depth: number)}
  {@const { agent, session, attention } = agentNode}
  <li>
    <div
      class="row"
      class:selected={ui.selectedAgentId === agent.id}
      class:shown={inOtherPane.has(agent.id)}
      style:--depth={depth}
      oncontextmenu={(e) => openMenu(e, agentMenu(agentNode, workspace))}
      role="none"
    >
      <button class="node" onclick={() => ui.select(agent.id)} onpointerdown={(e) => dockDrag.begin(e, { kind: "agent", agentId: agent.id }, agent.name)} aria-current={ui.selectedAgentId === agent.id} title={agentTitle(agent.name, agent.id)}>
        <span class="chevron empty" aria-hidden="true">▸</span>
        <StatusMark {session} {attention} />
        <span class="label">{agent.name}</span>
        <span class="provider" title={treeStore.providerName(agent.provider)}>{PROVIDER_TAG[agent.provider] ?? agent.provider}</span>
      </button>
      {@render more(() => agentMenu(agentNode, workspace), agent.name)}
    </div>
  </li>
{/snippet}

{#snippet workspaceRows(node: WorkspaceNode, depth: number, label: string)}
  {@const { workspace } = node}
  <li>
    <div class="row" class:selected={ui.focusedWorkspaceId === workspace.id} style:--depth={depth} oncontextmenu={(e) => openMenu(e, workspaceMenu(node))} role="none">
      <button
        class="node"
        onclick={() => { ui.selectWorkspace(workspace.id); ui.toggle(workspace.id); }}
        onpointerdown={(e) => dragWorkspace(e, workspace, label)}
        title="{workspace.path}{workspace.branch ? ` (${workspace.branch})` : ''}"
        aria-expanded={!ui.collapsed.has(workspace.id)}
      >
        {@render toggle(workspace.id)}
        <span class="label" class:missing={workspace.missing}>{label}</span>
        {#if workspace.missing}<span class="tag warn" title="The folder {workspace.path} no longer exists">missing</span>{/if}
        {@render attentionBadge(node.attention)}
        {@render runningBadge(node.running, workspace.id)}
      </button>
      <button class="quick" title="Review changes" aria-label="Review changes in {label}" onclick={() => ui.openReview(workspace)}>{@render glyph("M8 2.5v6M5 5.5h6M5 12.5h6")}</button>
      <button class="quick" title="New agent…" aria-label="New agent in {label}" onclick={() => ui.open({ kind: "agent", workspaceId: workspace.id })}>{@render glyph("M8 3v10M3 8h10")}</button>
      {@render more(() => workspaceMenu(node), label)}
    </div>
    {#if !ui.collapsed.has(workspace.id)}
      <ul>
        {#each node.agents as agentNode (agentNode.agent.id)}
          {@render agentRow(agentNode, workspace, depth + 1)}
        {:else}
          {@render placeholder(depth + 1, "No agents.", [["New agent…", () => ui.open({ kind: "agent", workspaceId: workspace.id })]])}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

{#snippet repoRows(node: RepoNode, depth: number)}
  {@const { repo } = node}
  {@const key = `repo:${repo.id}`}
  <li data-drop={key} class:drop={dropTarget === key}>
    <div class="row repo" class:top={depth === 0} style:--depth={depth} oncontextmenu={(e) => openMenu(e, repoMenu(node))} role="none">
      <button class="node" onclick={() => ui.toggle(repo.id)} onpointerdown={(e) => dragRepo(e, repo)} title={repo.rootPath} aria-expanded={!ui.collapsed.has(repo.id)}>
        {@render toggle(repo.id)}
        <span class="label">{repo.name}</span>
        {@render attentionBadge(node.attention)}
        {@render runningBadge(node.running, repo.id)}
      </button>
      <button class="quick" title="New workspace…" aria-label="New workspace in {repo.name}" onclick={() => ui.open({ kind: "workspace", repoId: repo.id, featureId: null })}>{@render glyph("M8 3v10M3 8h10")}</button>
      {@render more(() => repoMenu(node), repo.name)}
    </div>
    {#if !ui.collapsed.has(repo.id)}
      <ul>
        {#each node.workspaces as workspaceNode (workspaceNode.workspace.id)}
          {@render workspaceRows(workspaceNode, depth + 1, workspaceNode.workspace.name)}
        {:else}
          {@const inFeatures = treeStore.tree.workspaces.some((w) => w.repoId === repo.id && w.featureId)}
          {@render placeholder(depth + 1, inFeatures ? "No workspaces outside features." : "No workspaces.", [["New workspace…", () => ui.open({ kind: "workspace", repoId: repo.id, featureId: null })]])}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

{#snippet featureRows(node: FeatureNode)}
  {@const { feature, folder } = node}
  {@const key = `feature:${feature.id}`}
  <li data-drop={key} class:drop={dropTarget === key}>
    <div class="row feature" style:--depth={1} oncontextmenu={(e) => openMenu(e, featureMenu(node))} role="none">
      <button class="node" onclick={() => ui.toggle(feature.id)} title="Branch {feature.branch} · {feature.folder}" aria-expanded={!ui.collapsed.has(feature.id)}>
        {@render toggle(feature.id)}
        <span class="label" class:missing={folder?.workspace.missing}>{feature.name}</span>
        {@render attentionBadge(node.attention)}
        {@render runningBadge(node.running, feature.id)}
      </button>
      {#if folder}
        <button class="quick" title="New feature-level agent…" aria-label="New agent in {feature.name}" onclick={() => ui.open({ kind: "agent", workspaceId: folder.workspace.id })}>{@render glyph("M8 3v10M3 8h10")}</button>
      {/if}
      {@render more(() => featureMenu(node), feature.name)}
    </div>
    {#if !ui.collapsed.has(feature.id)}
      <ul>
        {#if folder}
          {#each folder.agents as agentNode (agentNode.agent.id)}
            {@render agentRow(agentNode, folder.workspace, 2)}
          {/each}
        {/if}
        {#each node.workspaces as workspaceNode (workspaceNode.workspace.id)}
          {@render workspaceRows(workspaceNode, 2, repoName(workspaceNode))}
        {/each}
        {#if !node.workspaces.length && !folder?.agents.length}
          {@render placeholder(2, "Empty.", featureLinks(feature, folder?.workspace))}
        {/if}
      </ul>
    {/if}
  </li>
{/snippet}

<nav aria-label="Projects">
  <header>
    <h2>Projects</h2>
    <button class="icon-button" title="New project or repo" aria-label="New project or repo" onclick={(e) => openMenu(e, addMenu())}>+</button>
  </header>

  {#if treeStore.loaded && empty}
    <div class="empty">
      <p>No repos yet.</p>
      <div class="buttons">
        <button class="primary" onclick={() => ui.open({ kind: "repo", projectId: null })}>New repo</button>
        <button onclick={() => ui.open({ kind: "project" })}>New project</button>
      </div>
    </div>
  {/if}

  <ul class="tree" data-drop="top" class:drop={dropTarget === "top"}>
    {#each nodes.projects as node (node.project.id)}
      {@const { project } = node}
      {@const key = `project:${project.id}`}
      <li data-drop={key} class:drop={dropTarget === key}>
        <div class="row project" style:--depth={0} oncontextmenu={(e) => openMenu(e, projectMenu(node))} role="none">
          <button class="node" onclick={() => ui.toggle(project.id)} aria-expanded={!ui.collapsed.has(project.id)}>
            {@render toggle(project.id)}
            <span class="label">{project.name}</span>
            {@render attentionBadge(node.attention)}
            {@render runningBadge(node.running, project.id)}
          </button>
          {@render more(() => projectMenu(node), project.name)}
        </div>
        {#if !ui.collapsed.has(project.id)}
          <ul>
            {#each node.features as featureNode (featureNode.feature.id)}
              {@render featureRows(featureNode)}
            {/each}
            {#each node.repos as repoNode (repoNode.repo.id)}
              {@render repoRows(repoNode, 1)}
            {/each}
            {#if !node.features.length && !node.repos.length}
              {@render placeholder(1, "Drag repos here, or", [["New repo…", () => ui.open({ kind: "repo", projectId: project.id })]])}
            {/if}
          </ul>
        {/if}
      </li>
    {/each}
    {#each nodes.repos as repoNode (repoNode.repo.id)}
      {@render repoRows(repoNode, 0)}
    {/each}
  </ul>
</nav>

{#if treeDrag.active}
  {@const drag = treeDrag.active}
  <div class="ghost" class:refused={!dropTarget} style:left="min({drag.x + 12}px, calc(100vw - 250px))" style:top="min({drag.y + 12}px, calc(100vh - 32px))" aria-hidden="true">{drag.label}</div>
{/if}

<style>
  nav {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px 8px 6px 12px;
  }
  header h2 {
    flex: 1;
    margin: 0;
  }
  .icon-button {
    width: 24px;
    height: 22px;
    padding: 0;
    line-height: 1;
  }
  .empty {
    padding: 8px 12px;
    color: var(--muted);
  }
  .empty p {
    margin: 0 0 8px;
  }
  .empty .buttons {
    display: flex;
    gap: 6px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* Fills the panel, so the space below the last row takes repos out of their projects. */
  .tree {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding-bottom: 8px;
  }
  /* The drop zone under a dragged repo or workspace. */
  .tree.drop,
  li.drop > .row {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  li.drop > .row {
    background: var(--hover);
  }
  .ghost {
    position: fixed;
    z-index: 50;
    max-width: 240px;
    padding: 2px var(--space-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--accent);
    border-radius: 3px;
  }
  .ghost.refused {
    border-style: dashed;
    border-color: var(--muted);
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
  /* Visible in another split pane. */
  .row.shown {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  /* Matches a .node's padding and gap, so its text lines up with sibling rows'. */
  .row.placeholder {
    gap: 5px;
    padding-top: 2px;
    padding-bottom: 2px;
    font-size: 12px;
    color: var(--muted);
  }
  .row.placeholder > .chevron {
    margin-left: 4px;
  }
  .row.placeholder:hover {
    background: none;
  }
  .link {
    padding: 0;
    color: var(--accent);
    background: none;
    border: 0;
  }
  .link:hover:not(:disabled) {
    background: none;
    text-decoration: underline;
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
  .project .label,
  .repo.top .label {
    font-weight: 600;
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
  /* The agent's type, where its run state used to be spelled out (the status mark shows that). */
  .provider {
    flex: none;
    font-size: 11px;
    color: var(--muted);
  }
  .tag {
    flex: none;
    padding: 0 5px;
    font-size: 10px;
    border-radius: 8px;
  }
  .tag.warn {
    color: var(--bg);
    background: var(--warn);
  }
  .badge {
    flex: none;
    min-width: 16px;
    padding: 0 4px;
    font-size: 10px;
    text-align: center;
    color: var(--bg);
    background: var(--ok);
    border-radius: 8px;
  }
  .more {
    flex: none;
    width: 20px;
    padding: 0;
    color: var(--muted);
    background: none;
    border: 0;
    visibility: hidden;
  }
  .row:hover .more,
  .row.selected .more,
  .more:focus-visible {
    visibility: visible;
  }
  /* Not `visibility`: hidden, they would still take width from every workspace's name. */
  .quick {
    display: none;
    flex: none;
    place-items: center;
    width: 20px;
    padding: 0;
    color: var(--muted);
    background: none;
    border: 0;
  }
  .row:hover .quick,
  .row.selected .quick,
  .row:focus-within .quick {
    display: grid;
  }
  .quick:hover:not(:disabled) {
    color: var(--text);
    background: none;
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
