// Docking a pane by dragging: what a pointer position means and what a drop does. Pure, like layout.ts.

import {
  insertAtEdge,
  insertAtRoot,
  insertBetween,
  isSplit,
  MAX_PANES,
  measure,
  newPane,
  removeLeaf,
  renameLeaf,
  sameShape,
  splitAt,
  lockAllows,
  withTree,
  type Layout,
  type LayoutNode,
  type PlaceOf,
  type Rect,
  type Side,
} from "./layout";

/** An existing pane, or an agent from the sidebar (which may already be in a pane). */
export type DockSource = { kind: "pane"; paneId: string } | { kind: "agent"; agentId: string };

export type DropTarget =
  /** Swaps with the pane, or from the sidebar, replaces what it shows. */
  | { kind: "center"; paneId: string }
  /** Shares the pane's room. */
  | { kind: "edge"; paneId: string; side: Side }
  /** A new child on the boundary before `children[index]` of the split at `path`. */
  | { kind: "between"; path: number[]; index: number }
  /** Along a whole side of the pane area. */
  | { kind: "root"; side: Side };

/** How close to the pane area's edge counts as that edge. */
const ROOT_EDGE_PX = 12;
/** How close to a divider, either way, counts as between its panes. */
const BETWEEN_PX = 14;
/** The share of a pane, from each side, that docks there. The middle is the swap. */
const EDGE_SHARE = 0.3;
const OPPOSITE: Record<Side, Side> = { left: "right", right: "left", top: "bottom", bottom: "top" };

/** A sidebar agent already in a pane moves that pane, because a session has one view. */
function resolve(layout: Layout, source: DockSource): DockSource {
  if (source.kind === "pane") return source;
  const shown = layout.panes.find((p) => p.agentId === source.agentId);
  return shown ? { kind: "pane", paneId: shown.id } : source;
}

/**
 * Whether the middle of this pane refuses the drag. A locked pane keeps its agent, so another pane
 * can't swap with it, and only an agent inside its lock can replace it. Docking beside it can.
 */
export function centerLocked(layout: Layout, rawSource: DockSource, paneId: string, placeOf?: PlaceOf): boolean {
  const lock = layout.panes.find((p) => p.id === paneId)?.lock;
  if (!lock) return false;
  const source = resolve(layout, rawSource);
  return source.kind === "pane" || !lockAllows(lock, source.agentId, placeOf);
}

/** Whether this drag can make room: moving a pane keeps the count, and four is the limit. */
export function canAddPane(layout: Layout, source: DockSource): boolean {
  return resolve(layout, source).kind === "pane" || layout.panes.length < MAX_PANES;
}

function insert(root: LayoutNode, target: DropTarget, paneId: string): LayoutNode | null {
  const added = { paneId };
  switch (target.kind) {
    case "edge":
      return insertAtEdge(root, target.paneId, target.side, added);
    case "root":
      return insertAtRoot(root, target.side, added);
    case "between": {
      const split = splitAt(root, target.path);
      return split && target.index > 0 && target.index < split.children.length ? insertBetween(root, target.path, target.index, added) : null;
    }
    case "center":
      return null;
  }
}

function swap(root: LayoutNode, a: string, b: string): LayoutNode {
  const placeholder = "\0swap";
  return renameLeaf(renameLeaf(renameLeaf(root, a, placeholder), b, a), placeholder, b);
}

/**
 * The layout after a drop; `layout` itself if the drop would change nothing or no longer applies
 * (the layout can change under a drag, through a shortcut or a deleted agent).
 */
export function applyDrop(layout: Layout, rawSource: DockSource, target: DropTarget, placeOf?: PlaceOf): Layout {
  const source = resolve(layout, rawSource);
  if ((target.kind === "center" || target.kind === "edge") && !layout.panes.some((p) => p.id === target.paneId)) return layout;
  if (target.kind === "center" && centerLocked(layout, rawSource, target.paneId, placeOf)) return layout;

  if (source.kind === "agent") {
    if (target.kind === "center") {
      const panes = layout.panes.map((p) => (p.id === target.paneId ? { ...p, agentId: source.agentId } : p));
      return { ...layout, panes, focused: panes.findIndex((p) => p.id === target.paneId) };
    }
    if (layout.panes.length >= MAX_PANES) return layout;
    const pane = newPane(source.agentId);
    const root = insert(layout.root, target, pane.id);
    return root ? withTree(layout, root, [...layout.panes, pane], layout.panes.length) : layout;
  }

  const focused = layout.panes.findIndex((p) => p.id === source.paneId);
  if (focused < 0) return layout;
  if (target.kind === "center") {
    return target.paneId === source.paneId ? layout : withTree(layout, swap(layout.root, source.paneId, target.paneId), layout.panes, focused);
  }
  if (target.kind === "edge" && target.paneId === source.paneId) {
    if (isSplit(layout)) return layout;
    // A lone pane docks against a new empty pane, so any first drag can start a split.
    const empty = newPane();
    return withTree(layout, insertAtEdge(layout.root, source.paneId, OPPOSITE[target.side], { paneId: empty.id }), [...layout.panes, empty], focused);
  }
  // Insert before removing, because a `between` target's path is only good for the current tree.
  const moving = "\0moving";
  const inserted = insert(layout.root, target, moving);
  const removed = inserted && removeLeaf(inserted, source.paneId);
  if (!removed) return layout;
  const root = renameLeaf(removed, moving, source.paneId);
  return sameShape(root, layout.root) ? layout : withTree(layout, root, layout.panes, focused);
}

/** Where the dragged agent would end up. Null if the drop would change nothing. */
export function dropPreview(layout: Layout, source: DockSource, target: DropTarget, placeOf?: PlaceOf): Rect | null {
  const next = applyDrop(layout, source, target, placeOf);
  if (next === layout) return null;
  const id = next.panes[next.focused]?.id;
  return (id && measure(next.root).panes[id]) || null;
}

/** What the pointer at (`x`, `y`), in pixels from the pane area's corner, would dock to. */
export function dropTargetAt(
  layout: Layout,
  source: DockSource,
  x: number,
  y: number,
  width: number,
  height: number,
  placeOf?: PlaceOf,
): DropTarget | null {
  if (width <= 0 || height <= 0 || x < 0 || y < 0 || x > width || y > height) return null;
  const target = findTarget(layout, source, x, y, width, height);
  return target && applyDrop(layout, source, target, placeOf) !== layout ? target : null;
}

function findTarget(layout: Layout, source: DockSource, x: number, y: number, width: number, height: number): DropTarget | null {
  const { panes, dividers } = measure(layout.root);
  if (canAddPane(layout, source) && isSplit(layout)) {
    const edges: [number, Side][] = [[x, "left"], [width - x, "right"], [y, "top"], [height - y, "bottom"]];
    const [distance, side] = edges.reduce((best, edge) => (edge[0] < best[0] ? edge : best));
    if (distance <= ROOT_EDGE_PX) return { kind: "root", side };

    let nearest: DropTarget | null = null;
    let nearestDistance = BETWEEN_PX;
    for (const d of dividers) {
      const row = d.direction === "row";
      const across = Math.abs(row ? x - d.x * width : y - d.y * height);
      const along = row ? y / height - d.y : x / width - d.x;
      if (across <= nearestDistance && along >= 0 && along <= d.length) {
        nearest = { kind: "between", path: d.path, index: d.index };
        nearestDistance = across;
      }
    }
    if (nearest) return nearest;
  }

  const u = x / width;
  const v = y / height;
  for (const [paneId, r] of Object.entries(panes)) {
    if (u < r.x || u > r.x + r.w || v < r.y || v > r.y + r.h) continue;
    if (!canAddPane(layout, source)) return { kind: "center", paneId };
    const across = (u - r.x) / r.w;
    const down = (v - r.y) / r.h;
    const zones: [number, Side][] = [[across, "left"], [1 - across, "right"], [down, "top"], [1 - down, "bottom"]];
    const [share, side] = zones.reduce((best, zone) => (zone[0] < best[0] ? zone : best));
    return share < EDGE_SHARE ? { kind: "edge", paneId, side } : { kind: "center", paneId };
  }
  return null;
}
