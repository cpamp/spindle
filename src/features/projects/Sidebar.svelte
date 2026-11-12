<script lang="ts">
  // Project → (Feature) → Workspace → Agent. Right-click (or the ⋯ button) opens a node's menu.
  import { sessionStore } from "../../state/sessions.svelte";
  import { openWorkspaceFolder } from "../../services/projects";
  import { treeStore } from "../../state/tree.svelte";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import { start, stop } from "../agents/actions";
  import { startOptions } from "../agents/start";
  import { dockDrag } from "../layout/dockDrag.svelte";
  import { MAX_PANES } from "../layout/layout";
  import { attentionLabel, dotState, statusLabel } from "../sessions/status";
  import {
    agentOrder,
    buildTree,
    plural,
    type AgentNode,
    type AttentionRollup,
    type FeatureNode,
    type ProjectNode,
    type WorkspaceNode,
  } from "./tree";

  const projects = $derived(buildTree(treeStore.tree, sessionStore.sessions));
  /** Position for the Ctrl+1..9 hint. */
  const shortcutIndex = $derived(new Map(agentOrder(projects).map((id, i) => [id, i])));
  /** Agents visible in a pane other than the focused one. */
  const inOtherPane = $derived(
    new Set(ui.layout.panes.filter((_, i) => i !== ui.layout.focused).flatMap((p) => (p.agentId ? [p.agentId] : []))),
  );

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

  function projectMenu({ project, running }: ProjectNode): MenuItem[] {
    return [
      { label: "New feature…", action: () => ui.open({ kind: "feature", projectId: project.id }) },
      { label: "New workspace…", action: () => ui.open({ kind: "workspace", projectId: project.id, featureId: null }) },
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "project", project } }) },
      { label: "Edit project…", action: () => ui.open({ kind: "project", project }) },
      "separator",
      {
        label: "Delete project…",
        danger: true,
        disabled: running > 0,
        title: running > 0 ? stopReason : undefined,
        action: () => ui.open({ kind: "delete", target: { kind: "project", project } }),
      },
    ];
  }

  function featureMenu({ feature }: FeatureNode): MenuItem[] {
    return [
      {
        label: "New workspace…",
        action: () => ui.open({ kind: "workspace", projectId: feature.projectId, featureId: feature.id }),
      },
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "feature", projectId: feature.projectId, feature }) },
      { label: "Delete feature…", danger: true, action: () => ui.open({ kind: "delete", target: { kind: "feature", feature } }) },
    ];
  }

  function workspaceMenu({ workspace, running }: WorkspaceNode): MenuItem[] {
    return [
      { label: "New agent…", action: () => ui.open({ kind: "agent", workspaceId: workspace.id }) },
      { label: "Review changes", action: () => ui.openReview(workspace) },
      {
        label: "Open folder",
        disabled: workspace.missing,
        title: workspace.missing ? `${workspace.path} no longer exists` : workspace.path,
        action: () => ui.run(() => openWorkspaceFolder(workspace.id)),
      },
      "separator",
      { label: "Rename…", action: () => ui.open({ kind: "rename", target: { kind: "workspace", workspace } }) },
      {
        label: "Edit workspace…",
        action: () => ui.open({ kind: "workspace", projectId: workspace.projectId, featureId: workspace.featureId, workspace }),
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

  function agentMenu({ agent, session, live }: AgentNode, workspace: WorkspaceNode): MenuItem[] {
    const options = startOptions(agent, treeStore.provider(agent.provider), workspace.workspace, live);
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

{#snippet workspaceRows(node: WorkspaceNode, depth: number)}
  {@const { workspace } = node}
  <li>
    <div class="row" class:selected={ui.focusedWorkspaceId === workspace.id} style:--depth={depth} oncontextmenu={(e) => openMenu(e, workspaceMenu(node))} role="none">
      <button class="node" onclick={() => { ui.selectWorkspace(workspace.id); ui.toggle(workspace.id); }} title={workspace.path} aria-expanded={!ui.collapsed.has(workspace.id)}>
        {@render toggle(workspace.id)}
        <span class="icon" aria-hidden="true">{workspace.kind === "main" ? "⌂" : "▫"}</span>
        <span class="label" class:missing={workspace.missing}>{workspace.name}</span>
        {#if workspace.missing}<span class="tag warn" title="The folder {workspace.path} no longer exists">missing</span>{/if}
        {@render attentionBadge(node.attention)}
        {@render runningBadge(node.running, workspace.id)}
      </button>
      <button class="quick" title="Review changes" aria-label="Review changes in {workspace.name}" onclick={() => ui.openReview(workspace)}>{@render glyph("M8 2.5v6M5 5.5h6M5 12.5h6")}</button>
      <button class="quick" title="New agent…" aria-label="New agent in {workspace.name}" onclick={() => ui.open({ kind: "agent", workspaceId: workspace.id })}>{@render glyph("M8 3v10M3 8h10")}</button>
      {@render more(() => workspaceMenu(node), workspace.name)}
    </div>
    {#if !ui.collapsed.has(workspace.id)}
      <ul>
        {#each node.agents as agentNode (agentNode.agent.id)}
          {@const { agent, session, attention } = agentNode}
          <li>
            <div
              class="row"
              class:selected={ui.selectedAgentId === agent.id}
              class:shown={inOtherPane.has(agent.id)}
              style:--depth={depth + 1}
              oncontextmenu={(e) => openMenu(e, agentMenu(agentNode, node))}
              role="none"
            >
              <button class="node" onclick={() => ui.select(agent.id)} onpointerdown={(e) => dockDrag.begin(e, { kind: "agent", agentId: agent.id }, agent.name)} aria-current={ui.selectedAgentId === agent.id} title={agentTitle(agent.name, agent.id)}>
                <span class="chevron empty" aria-hidden="true">▸</span>
                <span class="dot {dotState(session)}" aria-hidden="true"></span>
                <span class="label">{agent.name}</span>
                {#if attention}
                  <span class="attention" class:weak={attention.strength !== "hook"} title={attentionLabel(attention)}>!</span>
                  <span class="status needs" class:weak={attention.strength !== "hook"}>{attention.strength === "hook" ? "needs attention" : "attention?"}</span>
                {:else}
                  <span class="status">{session ? statusLabel(session.status, session.activity) : treeStore.providerName(agent.provider)}</span>
                {/if}
              </button>
              {@render more(() => agentMenu(agentNode, node), agent.name)}
            </div>
          </li>
        {:else}
          <li class="row placeholder" style:--depth={depth + 1}>
            <span class="chevron empty" aria-hidden="true">▸</span>
            No agents.
            <button class="link" onclick={() => ui.open({ kind: "agent", workspaceId: workspace.id })}>New agent…</button>
          </li>
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<nav aria-label="Projects">
  <header>
    <h2>Projects</h2>
    <button class="icon-button" title="New project" aria-label="New project" onclick={() => ui.open({ kind: "project" })}>+</button>
  </header>

  {#if treeStore.loaded && projects.length === 0}
    <div class="empty">
      <p>No projects yet.</p>
      <button class="primary" onclick={() => ui.open({ kind: "project" })}>New project</button>
    </div>
  {/if}

  <ul class="tree">
    {#each projects as node (node.project.id)}
      {@const { project } = node}
      {@const hasChildren = node.features.length + node.workspaces.length > 0}
      <li>
        <div class="row project" style:--depth={0} oncontextmenu={(e) => openMenu(e, projectMenu(node))} role="none">
          <button class="node" onclick={() => ui.toggle(project.id)} title={project.rootPath} aria-expanded={!ui.collapsed.has(project.id)}>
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
              {@const { feature } = featureNode}
              <li>
                <div class="row" style:--depth={1} oncontextmenu={(e) => openMenu(e, featureMenu(featureNode))} role="none">
                  <button class="node" onclick={() => ui.toggle(feature.id)} aria-expanded={!ui.collapsed.has(feature.id)}>
                    {@render toggle(feature.id)}
                    <span class="icon" aria-hidden="true">◇</span>
                    <span class="label">{feature.name}</span>
                    {@render attentionBadge(featureNode.attention)}
                    {@render runningBadge(featureNode.running, feature.id)}
                  </button>
                  {@render more(() => featureMenu(featureNode), feature.name)}
                </div>
                {#if !ui.collapsed.has(feature.id)}
                  <ul>
                    {#each featureNode.workspaces as workspaceNode (workspaceNode.workspace.id)}
                      {@render workspaceRows(workspaceNode, 2)}
                    {:else}
                      <li class="row placeholder" style:--depth={2}>
                        <span class="chevron empty" aria-hidden="true">▸</span>
                        No workspaces.
                        <button class="link" onclick={() => ui.open({ kind: "workspace", projectId: feature.projectId, featureId: feature.id })}>New workspace…</button>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </li>
            {/each}
            {#each node.workspaces as workspaceNode (workspaceNode.workspace.id)}
              {@render workspaceRows(workspaceNode, 1)}
            {/each}
            {#if !hasChildren}
              <li class="row placeholder" style:--depth={1}>
                <span class="chevron empty" aria-hidden="true">▸</span>
                No workspaces.
                <button class="link" onclick={() => ui.open({ kind: "workspace", projectId: project.id, featureId: null })}>New workspace…</button>
              </li>
            {/if}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
</nav>

<style>
  nav {
    display: flex;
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
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .tree {
    overflow-y: auto;
    padding-bottom: 8px;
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
  .project .label {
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
  .icon {
    flex: none;
    width: 12px;
    color: var(--muted);
    text-align: center;
  }
  .status {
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
  .status.needs {
    color: var(--attention);
  }
  .status.needs.weak {
    color: var(--muted);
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
