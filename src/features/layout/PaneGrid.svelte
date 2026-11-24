<script lang="ts">
  // The main area's panes. Each pane is keyed by its stable ID and positioned from the layout tree
  // rather than nested in it: a nested pane would be re-created, re-attaching its terminal, whenever
  // docking gave it a new parent.
  import { treeStore } from "../../state/tree.svelte";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import AgentPanel from "../agents/AgentPanel.svelte";
  import { canAddPane, centerLocked, dropPreview, type DockSource } from "./dock";
  import { dockDrag } from "./dockDrag.svelte";
  import {
    canLock,
    isSplit,
    LOCK_SCOPES,
    lockFor,
    MAX_PANES,
    measure,
    moveDivider,
    selectionTarget,
    type Divider,
    type Layout,
    type LockScope,
    type Rect,
    type Side,
  } from "./layout";
  import { lockName } from "./lockName";

  const KEY_STEP = 0.02;

  let grid = $state<HTMLElement>();
  /** The layout a divider drag would commit. Applied on release, so a PTY isn't resized every frame. */
  let resizing = $state<{ path: number[]; index: number; draft: Layout } | null>(null);

  const layout = $derived(ui.layout);
  const count = $derived(layout.panes.length);
  const split = $derived(isSplit(layout));
  const hasAgents = $derived(treeStore.tree.agents.length > 0);
  const measured = $derived(measure(layout.root));
  /** Where a selected agent will go, marked while that isn't the focused pane. */
  const selectionPane = $derived(selectionTarget(layout));

  const drag = $derived(dockDrag.active);
  const target = $derived(dockDrag.target);
  const preview = $derived(drag && target ? dropPreview(layout, drag.source, target, treeStore.placeOf) : null);
  /** Moving between panes and along the edges adds room, so they're offered only if that's allowed. */
  const canAdd = $derived(drag ? canAddPane(layout, drag.source) : false);
  /** The pane under the pointer, shown even if dropping here would change nothing. */
  const compassEntry = $derived.by(() => {
    if (!drag || !grid || target?.kind === "between" || target?.kind === "root") return undefined;
    const size = grid.getBoundingClientRect();
    const u = (drag.x - size.left) / size.width;
    const v = (drag.y - size.top) / size.height;
    return Object.entries(measured.panes).find(([, r]) => u >= r.x && u <= r.x + r.w && v >= r.y && v <= r.y + r.h);
  });
  const compassPane = $derived(compassEntry?.[1]);
  const compassLocked = $derived(drag && compassEntry ? centerLocked(layout, drag.source, compassEntry[0], treeStore.placeOf) : false);
  const compassSide = $derived(target?.kind === "edge" ? target.side : target?.kind === "center" ? "center" : null);
  const guide = $derived.by(() => {
    if (!resizing) return null;
    const { path, index } = resizing;
    return measure(resizing.draft.root).dividers.find((d) => d.index === index && d.path.join() === path.join()) ?? null;
  });

  $effect(() => {
    dockDrag.grid = grid ?? null;
    return () => {
      dockDrag.grid = null;
    };
  });

  const box = (r: Rect) => `left:${r.x * 100}%;top:${r.y * 100}%;width:${r.w * 100}%;height:${r.h * 100}%`;

  /** A header's free space starts a drag; its buttons keep working. */
  function startDrag(event: PointerEvent, source: DockSource, label: string) {
    const element = event.target as Element;
    if (element.closest("[data-dock-handle]") && !element.closest("button")) dockDrag.begin(event, source, label);
  }

  /** "Lock to …" for each scope, ticking the current one, then "Unlock pane" if it's locked. */
  function lockItems(index: number): MenuItem[] {
    const pane = layout.panes[index];
    const place = pane?.agentId ? treeStore.placeOf(pane.agentId) : undefined;
    if (!split || !pane || !place) return [];
    const blocked = !pane.lock && !canLock(layout, index);
    const items: MenuItem[] = LOCK_SCOPES.map((scope: LockScope) => {
      const lock = lockFor(place, scope);
      const name = lock && scope !== "agent" ? lockName(treeStore.tree, lock) : undefined;
      return {
        label: `Lock to ${scope}${name ? ` “${name}”` : ""}`,
        checked: pane.lock?.scope === scope,
        disabled: blocked || !lock,
        title: blocked ? "One pane has to stay unlocked" : !lock ? "This agent's workspace isn't in a feature" : undefined,
        action: () => ui.lockPane(index, scope),
      };
    });
    if (pane.lock) items.push({ label: "Unlock pane", action: () => ui.lockPane(index, null) });
    return [...items, "separator"];
  }

  function paneMenu(event: MouseEvent, index: number) {
    const element = event.target as Element;
    // The lock button's own menu is the lock choices; the header's other buttons keep the browser's.
    if (!element.closest("[data-dock-handle], .empty") || element.closest("button:not([data-lock])")) return;
    event.preventDefault();
    if (element.closest("[data-lock]")) {
      ui.menu = { x: event.clientX, y: event.clientY, items: lockItems(index).slice(0, -1) };
      return;
    }
    const full = count >= MAX_PANES;
    const title = full ? `A view holds ${MAX_PANES} panes` : undefined;
    const items: MenuItem[] = [
      ...lockItems(index),
      { label: "Split right", disabled: full, title, action: () => ui.splitFocused("right") },
      { label: "Split down", disabled: full, title, action: () => ui.splitFocused("bottom") },
    ];
    if (split) items.push("separator", { label: "Close pane", action: () => ui.closePane(index) });
    ui.menu = { x: event.clientX, y: event.clientY, items };
  }

  const splitPx = (d: Divider) => {
    const size = grid?.getBoundingClientRect();
    return (d.direction === "row" ? (size?.width ?? 0) : (size?.height ?? 0)) * d.extent;
  };

  /** The divider at a pointer position, as a share of its split. */
  function draftAt(d: Divider, x: number, y: number): Layout {
    const size = grid?.getBoundingClientRect();
    if (!size) return layout;
    const unit = d.direction === "row" ? (x - size.left) / size.width : (y - size.top) / size.height;
    return moveDivider(layout, d.path, d.index, (unit - d.start) / d.extent, splitPx(d));
  }

  function startResize(event: PointerEvent, d: Divider) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    resizing = { path: d.path, index: d.index, draft: layout };

    const move = (e: PointerEvent) => {
      if (resizing) resizing.draft = draftAt(d, e.clientX, e.clientY);
    };
    const finish = (commit: boolean) => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("lostpointercapture", cancel);
      window.removeEventListener("keydown", key, { capture: true });
      if (commit && resizing) ui.setSizes(resizing.draft);
      resizing = null;
    };
    const up = () => finish(true);
    const cancel = () => finish(false);
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      finish(false);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("lostpointercapture", cancel);
    window.addEventListener("keydown", key, { capture: true });
  }

  /** The divider's position as a share of its split. */
  const dividerShare = (d: Divider) => ((d.direction === "row" ? d.x : d.y) - d.start) / d.extent;

  function resizeByKey(event: KeyboardEvent, d: Divider) {
    const keys = d.direction === "row" ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 };
    const step = keys[event.key as keyof typeof keys];
    if (!step) return;
    event.preventDefault();
    ui.setSizes(moveDivider(layout, d.path, d.index, dividerShare(d) + step * KEY_STEP, splitPx(d)));
  }

  const sides: { side: Side | "center"; label: string }[] = [
    { side: "top", label: "↑" },
    { side: "left", label: "←" },
    { side: "center", label: "■" },
    { side: "right", label: "→" },
    { side: "bottom", label: "↓" },
  ];
</script>

<div bind:this={grid} class="panes" role="group" aria-label={split ? `${count} panes` : "Agent"}>
  {#each layout.panes as pane, index (pane.id)}
    <!-- An agent docked in the review shows there instead: a session has one view. -->
    {@const agent = pane.agentId && pane.agentId !== ui.review?.agentId ? treeStore.tree.agents.find((a) => a.id === pane.agentId) : undefined}
    {@const focused = index === layout.focused && ui.panesVisible}
    {@const rect = measured.panes[pane.id]}
    <!-- Clicking or tabbing into a pane makes it the target for sidebar selection and shortcuts. -->
    <div
      class="pane"
      class:focused={focused && split}
      class:next={split && ui.panesVisible && index === selectionPane && index !== layout.focused}
      class:source={drag?.source.kind === "pane" && drag.source.paneId === pane.id}
      style={rect ? box(rect) : undefined}
      onpointerdowncapture={() => ui.focusPane(index)}
      onpointerdown={(e) => agent && startDrag(e, { kind: "pane", paneId: pane.id }, agent.name)}
      onfocusin={() => ui.focusPane(index)}
      oncontextmenu={(e) => paneMenu(e, index)}
      role="none"
    >
      {#if agent}
        {#key agent.id}
          <AgentPanel
            {agent}
            {focused}
            dockable
            lock={pane.lock}
            lockable={canLock(layout, index)}
            onToggleLock={split ? () => ui.toggleLock(index) : undefined}
            onClose={split ? () => ui.closePane(index) : undefined}
          />
        {/key}
      {:else}
        <div class="empty">
          {#if split}
            <button class="close" title="Close pane" aria-label="Close pane" onclick={() => ui.closePane(index)}>×</button>
          {/if}
          {#if !treeStore.loaded}
            <p>Loading…</p>
          {:else if hasAgents}
            <p>{split ? (focused ? "Empty pane." : "Empty pane. Click here, then pick an agent.") : "No agent selected."}</p>
            <p class="hint">Click an agent in the sidebar, drag it here, or press Ctrl+1 … Ctrl+9.</p>
          {:else if !focused}
            <p>Empty pane.</p>
          {:else if treeStore.tree.projects.length === 0}
            <p>No projects yet.</p>
            <p class="hint">Add a repo with + in the sidebar, then add an agent to one of its workspaces.</p>
            <button class="primary" onclick={() => ui.open({ kind: "repo", projectId: null })}>New repo</button>
          {:else}
            <p>No agents yet.</p>
            <p class="hint">Right-click a workspace in the sidebar and choose New agent… (or press Ctrl+Shift+N).</p>
          {/if}
        </div>
      {/if}
    </div>
  {/each}

  {#each measured.dividers as d (`${d.path.join()}:${d.index}`)}
    {@const row = d.direction === "row"}
    <!-- A focusable separator with a value is an interactive widget (WAI-ARIA window splitter). -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="divider"
      class:row
      class:column={!row}
      class:offered={drag && canAdd}
      class:hit={target?.kind === "between" && target.index === d.index && target.path.join() === d.path.join()}
      style:left="{d.x * 100}%"
      style:top="{d.y * 100}%"
      style:width={row ? undefined : `${d.length * 100}%`}
      style:height={row ? `${d.length * 100}%` : undefined}
      role="separator"
      aria-orientation={row ? "vertical" : "horizontal"}
      aria-label="Resize panes"
      aria-valuenow={Math.round(dividerShare(d) * 100)}
      tabindex="0"
      onpointerdown={(e) => startResize(e, d)}
      onkeydown={(e) => resizeByKey(e, d)}
    ></div>
  {/each}

  {#if guide}
    <div
      class="guide"
      style:left="{guide.x * 100}%"
      style:top="{guide.y * 100}%"
      style:width={guide.direction === "row" ? "2px" : `${guide.length * 100}%`}
      style:height={guide.direction === "row" ? `${guide.length * 100}%` : "2px"}
    ></div>
  {/if}

  {#if drag}
    {#if canAdd}
      <div class="root-edges" aria-hidden="true"></div>
    {/if}
    {#if preview}
      <div class="preview" style={box(preview)} aria-hidden="true"></div>
    {/if}
    {#if compassPane}
      <div class="compass" style:left="{(compassPane.x + compassPane.w / 2) * 100}%" style:top="{(compassPane.y + compassPane.h / 2) * 100}%" aria-hidden="true">
        {#each sides as { side, label } (side)}
          <span class="cell {side}" class:active={compassSide === side} class:off={side === "center" ? compassLocked : !canAdd}>{label}</span>
        {/each}
      </div>
    {/if}
  {/if}
</div>

{#if drag}
  <!-- Kept inside the window, which would otherwise clip it at the bottom and right edges. -->
  <div class="ghost" style:left="min({drag.x + 12}px, calc(100vw - 250px))" style:top="min({drag.y + 12}px, calc(100vh - 32px))" aria-hidden="true">{drag.label}</div>
{/if}

<style>
  .panes {
    position: relative;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: var(--border);
  }
  .pane {
    position: absolute;
    min-width: 0;
    min-height: 0;
    background: var(--terminal-bg);
  }
  .pane.source {
    opacity: 0.6;
  }
  /* In a split, the focused pane gets an accent edge (inset, so nothing shifts). */
  .pane.focused::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    box-shadow: inset 0 2px 0 var(--accent);
  }
  /* The pane a selected agent will go to, while the focused pane is locked. */
  .pane.next::after {
    content: "";
    position: absolute;
    inset: 0 0 auto;
    z-index: 1;
    pointer-events: none;
    border-top: 2px dashed var(--accent);
  }
  /* A 1 px line with a wider grab area either side of it. */
  .divider {
    position: absolute;
    z-index: 2;
    outline: none;
    touch-action: none;
  }
  .divider::after {
    content: "";
    position: absolute;
    background: var(--border);
  }
  .divider.row {
    width: 7px;
    margin-left: -3px;
    cursor: col-resize;
  }
  .divider.column {
    height: 7px;
    margin-top: -3px;
    cursor: row-resize;
  }
  .divider.row::after {
    top: 0;
    bottom: 0;
    left: 3px;
    width: 1px;
  }
  .divider.column::after {
    top: 3px;
    right: 0;
    left: 0;
    height: 1px;
  }
  .divider:hover::after,
  .divider:focus-visible::after,
  .divider.offered::after {
    background: var(--accent);
  }
  .divider.hit.row::after {
    left: 1px;
    width: 5px;
    background: var(--accent);
  }
  .divider.hit.column::after {
    top: 1px;
    height: 5px;
    background: var(--accent);
  }
  .guide {
    position: absolute;
    z-index: 3;
    pointer-events: none;
    background: var(--accent);
  }
  .root-edges {
    position: absolute;
    inset: 0;
    z-index: 3;
    pointer-events: none;
    border: 2px dashed color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .preview {
    position: absolute;
    z-index: 3;
    pointer-events: none;
    background: color-mix(in srgb, var(--accent) 28%, transparent);
    border: 1px solid var(--accent);
    transition: left 70ms, top 70ms, width 70ms, height 70ms;
  }
  .compass {
    position: absolute;
    z-index: 4;
    display: grid;
    grid-template: repeat(3, 22px) / repeat(3, 22px);
    gap: 2px;
    pointer-events: none;
    transform: translate(-50%, -50%);
  }
  .cell {
    display: grid;
    place-items: center;
    font-size: 11px;
    line-height: 1;
    color: var(--text);
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 3px;
  }
  .cell.top { grid-area: 1 / 2; }
  .cell.left { grid-area: 2 / 1; }
  .cell.center { grid-area: 2 / 2; }
  .cell.right { grid-area: 2 / 3; }
  .cell.bottom { grid-area: 3 / 2; }
  .cell.active {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }
  .cell.off {
    opacity: 0.35;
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
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    height: 100%;
    padding: var(--space-4);
    text-align: center;
    color: var(--muted);
  }
  .empty p {
    margin: 0;
  }
  .empty .hint {
    max-width: 36ch;
  }
  .close {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    width: 22px;
    height: 20px;
    padding: 0;
    line-height: 1;
    color: var(--muted);
    background: none;
    border-color: transparent;
  }
</style>
