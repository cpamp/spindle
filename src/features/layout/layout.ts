// Split view (Spec §9): 1–4 panes in a tree of splits. Pure functions over plain data so the rules
// are unit-tested; `state/ui.svelte.ts` holds the reactive copy and persists it.

/** `row` = children side by side, `column` = children stacked. */
export type Direction = "row" | "column";

export type Side = "left" | "right" | "top" | "bottom";

/** What a locked pane is held to, narrowest first. */
export type LockScope = "agent" | "workspace" | "feature" | "repo" | "project";
export const LOCK_SCOPES: readonly LockScope[] = ["agent", "workspace", "feature", "repo", "project"];

/** A pane only shows agents inside this agent, workspace, feature, repo or project. */
export interface PaneLock {
  scope: LockScope;
  /** The ID of the agent, workspace, feature, repo or project. */
  id: string;
}

/** Where an agent sits in the tree, which decides whether a scoped lock lets it in. */
export interface AgentPlace {
  agent: string;
  workspace: string;
  /** Null for a workspace outside any feature, which can't be locked to by feature. */
  feature: string | null;
  /** Null for a feature's own folder, which belongs to no repo. */
  repo: string | null;
  /** Null for a repo outside any project. */
  project: string | null;
}
export type PlaceOf = (agentId: string) => AgentPlace | undefined;
const nowhere: PlaceOf = () => undefined;

export interface Pane {
  /** Stable key, so a pane's terminal survives other panes opening, closing and moving. */
  id: string;
  agentId: string | null;
  /**
   * Null when unlocked. A locked pane keeps its agent unless one inside its lock is selected or
   * dropped. At least one pane is always unlocked.
   */
  lock: PaneLock | null;
}

export interface Leaf {
  paneId: string;
}

/** Two or more children. `sizes` are shares summing to 1, and a child never splits the same way. */
export interface Split {
  direction: Direction;
  children: LayoutNode[];
  sizes: number[];
}

export type LayoutNode = Leaf | Split;

export interface Layout {
  /** Where the panes are. */
  root: LayoutNode;
  /**
   * Oldest first, and never reordered: a keyed list that moved a pane's DOM could lose its terminal's
   * state. `leaves(root)` gives the visual order.
   */
  panes: Pane[];
  /** Index in `panes` of the pane that keyboard input and sidebar selection go to. */
  focused: number;
  /** What "toggle split" restores when going back from a single pane. */
  lastSplit: LayoutNode;
  /** Pane IDs, most recently focused first, which decides the target if the focused pane is locked. */
  recent: string[];
}

/** A rectangle as shares of the pane area. */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The boundary before `children[index]` of the split at `path`. */
export interface Divider {
  path: number[];
  index: number;
  direction: Direction;
  /** The line's start; it runs along `length`, across the split's direction. */
  x: number;
  y: number;
  length: number;
  /** The split's start and size along its direction. */
  start: number;
  extent: number;
}

export const MAX_PANES = 4;
const MIN_PANE_PX: Record<Direction, number> = { row: 160, column: 90 };

let nextId = 0;
const newId = (): string => `pane-${Date.now().toString(36)}-${nextId++}`;
export const newPane = (agentId: string | null = null): Pane => ({ id: newId(), agentId, lock: null });

export const isLeaf = (node: LayoutNode): node is Leaf => "paneId" in node;

const evenSplit = (direction: Direction, children: LayoutNode[]): Split => ({
  direction,
  children,
  sizes: children.map(() => 1 / children.length),
});

const twoColumns = (): Split => evenSplit("row", [{ paneId: newId() }, { paneId: newId() }]);

export function singleLayout(agentId: string | null = null): Layout {
  const pane = newPane(agentId);
  return { root: { paneId: pane.id }, panes: [pane], focused: 0, lastSplit: twoColumns(), recent: [pane.id] };
}

export const focusedAgent = (layout: Layout): string | null => layout.panes[layout.focused]?.agentId ?? null;

export const isSplit = (layout: Layout): boolean => layout.panes.length > 1;

/** Pane IDs in visual order. */
export function leaves(node: LayoutNode): string[] {
  return isLeaf(node) ? [node.paneId] : node.children.flatMap(leaves);
}

/** Restores the tree's rules: no single-child splits, no child splitting like its parent, shares sum to 1. */
function tidy(node: LayoutNode): LayoutNode {
  if (isLeaf(node)) return node;
  const children: LayoutNode[] = [];
  const sizes: number[] = [];
  const total = node.sizes.reduce((sum, size) => sum + size, 0);
  node.children.forEach((raw, i) => {
    const child = tidy(raw);
    const size = (node.sizes[i] ?? 0) / total;
    if (!isLeaf(child) && child.direction === node.direction) {
      children.push(...child.children);
      sizes.push(...child.sizes.map((share) => share * size));
    } else {
      children.push(child);
      sizes.push(size);
    }
  });
  return children.length === 1 ? (children[0] as LayoutNode) : { direction: node.direction, children, sizes };
}

/** Removes a pane; the others in its split share the room. Null if nothing is left. */
export function removeLeaf(node: LayoutNode, paneId: string): LayoutNode | null {
  const remove = (current: LayoutNode): LayoutNode | null => {
    if (isLeaf(current)) return current.paneId === paneId ? null : current;
    const kept = current.children.map((child, i) => ({ child: remove(child), size: current.sizes[i] ?? 0 })).filter((k) => k.child);
    if (kept.length === 0) return null;
    return { direction: current.direction, children: kept.map((k) => k.child as LayoutNode), sizes: kept.map((k) => k.size) };
  };
  const result = remove(node);
  return result && tidy(result);
}

export function renameLeaf(node: LayoutNode, from: string, to: string): LayoutNode {
  if (isLeaf(node)) return node.paneId === from ? { paneId: to } : node;
  return { ...node, children: node.children.map((child) => renameLeaf(child, from, to)) };
}

export const sideDirection = (side: Side): Direction => (side === "left" || side === "right" ? "row" : "column");
const sideIsAfter = (side: Side): boolean => side === "right" || side === "bottom";

/** Puts a new pane against one side of `paneId`, sharing that pane's room. */
export function insertAtEdge(node: LayoutNode, paneId: string, side: Side, added: Leaf): LayoutNode {
  const direction = sideDirection(side);
  const after = sideIsAfter(side);
  if (isLeaf(node)) {
    if (node.paneId !== paneId) return node;
    return evenSplit(direction, after ? [node, added] : [added, node]);
  }
  const index = node.children.findIndex((child) => isLeaf(child) && child.paneId === paneId);
  if (index >= 0 && node.direction === direction) {
    const half = (node.sizes[index] ?? 0) / 2;
    const at = after ? index + 1 : index;
    const children = [...node.children];
    children.splice(at, 0, added);
    const sizes = [...node.sizes];
    sizes[index] = half;
    sizes.splice(at, 0, half);
    return { ...node, children, sizes };
  }
  return { ...node, children: node.children.map((child) => insertAtEdge(child, paneId, side, added)) };
}

/** Puts a new pane on the boundary before `children[index]`, taking a third from each neighbour. */
export function insertBetween(root: LayoutNode, path: number[], index: number, added: Leaf): LayoutNode {
  return updateSplit(root, path, (split) => {
    const before = split.sizes[index - 1] ?? 0;
    const after = split.sizes[index] ?? 0;
    const children = [...split.children];
    children.splice(index, 0, added);
    const sizes = [...split.sizes];
    sizes[index - 1] = (before * 2) / 3;
    sizes[index] = (after * 2) / 3;
    sizes.splice(index, 0, (before + after) / 3);
    return { ...split, children, sizes };
  });
}

/** Puts a new pane along a whole side of the pane area. */
export function insertAtRoot(root: LayoutNode, side: Side, added: Leaf): LayoutNode {
  const direction = sideDirection(side);
  const after = sideIsAfter(side);
  if (isLeaf(root) || root.direction !== direction) return evenSplit(direction, after ? [root, added] : [added, root]);
  const count = root.children.length;
  const others = root.sizes.map((size) => (size * count) / (count + 1));
  const share = 1 / (count + 1);
  return {
    ...root,
    children: after ? [...root.children, added] : [added, ...root.children],
    sizes: after ? [...others, share] : [share, ...others],
  };
}

export function splitAt(root: LayoutNode, path: number[]): Split | null {
  let node = root;
  for (const index of path) {
    if (isLeaf(node)) return null;
    const child = node.children[index];
    if (!child) return null;
    node = child;
  }
  return isLeaf(node) ? null : node;
}

function updateSplit(node: LayoutNode, path: number[], update: (split: Split) => Split): LayoutNode {
  if (isLeaf(node)) return node;
  const [index, ...rest] = path;
  if (index === undefined) return update(node);
  return { ...node, children: node.children.map((child, i) => (i === index ? updateSplit(child, rest, update) : child)) };
}

/** Same panes in the same places, whatever their sizes. */
export function sameShape(a: LayoutNode, b: LayoutNode): boolean {
  if (isLeaf(a) || isLeaf(b)) return isLeaf(a) && isLeaf(b) && a.paneId === b.paneId;
  return a.direction === b.direction && a.children.length === b.children.length && a.children.every((child, i) => sameShape(child, b.children[i] as LayoutNode));
}

/** Where everything is, as shares of the pane area. */
export function measure(root: LayoutNode): { panes: Record<string, Rect>; dividers: Divider[] } {
  const panes: Record<string, Rect> = {};
  const dividers: Divider[] = [];
  const visit = (node: LayoutNode, rect: Rect, path: number[]) => {
    if (isLeaf(node)) {
      panes[node.paneId] = rect;
      return;
    }
    const row = node.direction === "row";
    const start = row ? rect.x : rect.y;
    const extent = row ? rect.w : rect.h;
    let offset = start;
    node.children.forEach((child, index) => {
      const size = (node.sizes[index] ?? 0) * extent;
      if (index > 0) {
        dividers.push({
          path,
          index,
          direction: node.direction,
          x: row ? offset : rect.x,
          y: row ? rect.y : offset,
          length: row ? rect.h : rect.w,
          start,
          extent,
        });
      }
      visit(child, row ? { ...rect, x: offset, w: size } : { ...rect, y: offset, h: size }, [...path, index]);
      offset += size;
    });
  };
  visit(root, { x: 0, y: 0, w: 1, h: 1 }, []);
  return { panes, dividers };
}

/** The room a node needs along a direction. */
function minExtent(node: LayoutNode, direction: Direction): number {
  if (isLeaf(node)) return MIN_PANE_PX[direction];
  const sizes = node.children.map((child) => minExtent(child, direction));
  return node.direction === direction ? sizes.reduce((sum, size) => sum + size, 0) : Math.max(...sizes);
}

/**
 * Moves a divider to `position`, a share of its split's size, keeping its neighbours usable.
 * `extentPx` is the split's size on screen. Returns `layout` when there is no room to move.
 */
export function moveDivider(layout: Layout, path: number[], index: number, position: number, extentPx: number): Layout {
  const split = splitAt(layout.root, path);
  const first = split?.children[index - 1];
  const second = split?.children[index];
  if (!split || !first || !second || extentPx <= 0) return layout;
  const before = split.sizes.slice(0, index - 1).reduce((sum, size) => sum + size, 0);
  const pair = (split.sizes[index - 1] ?? 0) + (split.sizes[index] ?? 0);
  const low = minExtent(first, split.direction) / extentPx;
  const high = pair - minExtent(second, split.direction) / extentPx;
  if (low > high) return layout;
  const size = Math.min(high, Math.max(low, position - before));
  const root = updateSplit(layout.root, path, (s) => {
    const sizes = [...s.sizes];
    sizes[index - 1] = size;
    sizes[index] = pair - size;
    return { ...s, sizes };
  });
  return { ...layout, root, lastSplit: root };
}

/** Sets a new tree and pane list, remembering the tree for the split toggle. */
export function withTree(layout: Layout, root: LayoutNode, panes: Pane[], focused: number): Layout {
  return { ...layout, root, panes, focused, lastSplit: isLeaf(root) ? layout.lastSplit : root };
}

/** Opens an empty pane beside the focused one and focuses it. Four panes is the limit. */
export function splitFocused(layout: Layout, side: Side): Layout {
  const current = layout.panes[layout.focused];
  if (!current || layout.panes.length >= MAX_PANES) return layout;
  const pane = newPane();
  return withTree(layout, insertAtEdge(layout.root, current.id, side, { paneId: pane.id }), [...layout.panes, pane], layout.panes.length);
}

/**
 * Single pane ↔ the last split. Leaving a split keeps only the focused pane. Coming back gives that
 * pane its old place if it had one, and the other places are empty.
 */
export function toggleSplit(layout: Layout): Layout {
  const current = layout.panes[layout.focused];
  if (!current) return layout;
  if (isSplit(layout)) return { ...layout, root: { paneId: current.id }, panes: [{ ...current, lock: null }], focused: 0 };
  const ids = leaves(layout.lastSplit);
  const place = ids.includes(current.id) ? current.id : ids[0];
  const added: Pane[] = [];
  const fill = (node: LayoutNode): LayoutNode => {
    if (!isLeaf(node)) return { ...node, children: node.children.map(fill) };
    if (node.paneId === place) return { paneId: current.id };
    const pane = newPane();
    added.push(pane);
    return { paneId: pane.id };
  };
  return withTree(layout, fill(layout.lastSplit), [current, ...added], 0);
}

export function focusPane(layout: Layout, index: number): Layout {
  if (index < 0 || index >= layout.panes.length || index === layout.focused) return layout;
  return { ...layout, focused: index };
}

/** Moves focus to the next (`delta` 1) or previous (-1) pane on screen, wrapping around. */
export function cyclePane(layout: Layout, delta: number): Layout {
  const order = leaves(layout.root);
  const n = order.length;
  const at = order.indexOf(layout.panes[layout.focused]?.id ?? "");
  const next = order[(((at + delta) % n) + n) % n];
  return focusPane(layout, layout.panes.findIndex((p) => p.id === next));
}

/** Records the focused pane as the most recently used. The store calls this on every change. */
export function trackFocus(layout: Layout): Layout {
  const id = layout.panes[layout.focused]?.id;
  if (!id || layout.recent[0] === id) return layout;
  const known = new Set(layout.panes.map((p) => p.id));
  return { ...layout, recent: [id, ...layout.recent.filter((r) => r !== id && known.has(r))] };
}

/** The lock holding a pane to this agent's place at `scope`; null if it has nothing there to hold to. */
export function lockFor(place: AgentPlace, scope: LockScope): PaneLock | null {
  const id = place[scope];
  return id === null ? null : { scope, id };
}

/** Whether a pane with this lock may show the agent. An unlocked pane shows anything; no lock admits "none". */
export function lockAllows(lock: PaneLock | null, agentId: string | null, placeOf: PlaceOf = nowhere): boolean {
  if (!lock) return true;
  if (agentId === null) return false;
  if (lock.scope === "agent") return lock.id === agentId;
  return placeOf(agentId)?.[lock.scope] === lock.id;
}

/**
 * The index of the pane that a selected agent goes to. A pane locked to the agent's workspace,
 * feature, repo or project claims it first (the narrowest lock, then the last used), since that is what
 * the lock is for. Otherwise the focused pane if it's unlocked, or else the last used unlocked one.
 */
export function selectionTarget(layout: Layout, agentId: string | null = null, placeOf: PlaceOf = nowhere): number {
  const order = [...new Set([...layout.recent, ...leaves(layout.root)])];
  const indexOf = (id: string) => layout.panes.findIndex((p) => p.id === id);
  const claims = order
    .map(indexOf)
    .filter((i) => {
      const lock = layout.panes[i]?.lock;
      return lock && lock.scope !== "agent" && lockAllows(lock, agentId, placeOf);
    })
    .sort((a, b) => scopeRank(layout.panes[a]) - scopeRank(layout.panes[b]));
  if (claims[0] !== undefined) return claims[0];
  if (layout.panes[layout.focused] && !layout.panes[layout.focused]?.lock) return layout.focused;
  for (const id of order) {
    const index = indexOf(id);
    if (index >= 0 && !layout.panes[index]?.lock) return index;
  }
  return layout.focused;
}

const scopeRank = (pane: Pane | undefined): number => LOCK_SCOPES.indexOf(pane?.lock?.scope ?? "agent");

/** Whether this pane may be locked now: at least one other pane must stay unlocked. */
export const canLock = (layout: Layout, index: number): boolean =>
  Boolean(layout.panes[index]?.agentId) && layout.panes.some((p, i) => i !== index && !p.lock);

/**
 * Locks a pane (or changes what it's locked to), or unlocks it with `null`. Refused if that would
 * leave every pane locked, or the pane is empty.
 */
export function setLock(layout: Layout, index: number, lock: PaneLock | null): Layout {
  const pane = layout.panes[index];
  if (!pane) return layout;
  if (lock && (!pane.agentId || (!pane.lock && !canLock(layout, index)))) return layout;
  if (pane.lock?.scope === lock?.scope && pane.lock?.id === lock?.id) return layout;
  return { ...layout, panes: layout.panes.map((p, i) => (i === index ? { ...p, lock } : p)) };
}

/** Unlocks a locked pane, or locks one to its agent, the default lock. */
export function toggleLock(layout: Layout, index: number): Layout {
  const pane = layout.panes[index];
  if (!pane) return layout;
  return setLock(layout, index, pane.lock || !pane.agentId ? null : { scope: "agent", id: pane.agentId });
}

/** Restores "one pane is unlocked" by unlocking the most recently used pane. */
function keepOneUnlocked(layout: Layout): Layout {
  if (layout.panes.some((p) => !p.lock)) return layout;
  const known = layout.recent.find((id) => layout.panes.some((p) => p.id === id)) ?? layout.panes[layout.focused]?.id;
  return { ...layout, panes: layout.panes.map((p) => (p.id === known ? { ...p, lock: null } : p)) };
}

/**
 * Shows an agent. If a pane already shows it, that pane gets focus (one view per session: its
 * PTY has one size), locked or not. Otherwise it replaces what the target pane shows.
 */
export function showAgent(layout: Layout, agentId: string | null, placeOf: PlaceOf = nowhere): Layout {
  if (agentId !== null) {
    const existing = layout.panes.findIndex((p) => p.agentId === agentId);
    if (existing >= 0) return focusPane(layout, existing);
  }
  const target = selectionTarget(layout, agentId, placeOf);
  const panes = layout.panes.map((p, i) => (i === target ? { ...p, agentId } : p));
  return { ...layout, panes, focused: target };
}

/** Closes a pane; the last pane can't be closed (it is emptied instead). */
export function closePane(layout: Layout, index: number): Layout {
  const closing = layout.panes[index];
  if (!closing) return layout;
  if (layout.panes.length === 1) return { ...layout, panes: layout.panes.map((p) => ({ ...p, agentId: null, lock: null })) };
  const root = removeLeaf(layout.root, closing.id) ?? layout.root;
  const panes = layout.panes.filter((_, i) => i !== index);
  const focused = index < layout.focused ? layout.focused - 1 : Math.min(layout.focused, panes.length - 1);
  return keepOneUnlocked(withTree(layout, root, panes, focused));
}

/**
 * Saved layouts from before projects grouped repos lock "project"s that are repos now, under the
 * same IDs. Those become repo locks. The same layout comes back when there are none.
 */
export function upgradeProjectLocks(layout: Layout, repoIds: ReadonlySet<string>): Layout {
  if (!layout.panes.some((p) => p.lock?.scope === "project" && repoIds.has(p.lock.id))) return layout;
  return {
    ...layout,
    panes: layout.panes.map((p) =>
      p.lock?.scope === "project" && repoIds.has(p.lock.id) ? { ...p, lock: { scope: "repo", id: p.lock.id } } : p,
    ),
  };
}

/** Empties panes whose agent no longer exists (deleted, or its repo removed), which unlocks them. */
export function forgetMissingAgents(layout: Layout, known: ReadonlySet<string>): Layout {
  if (layout.panes.every((p) => p.agentId === null || known.has(p.agentId))) return layout;
  const panes = layout.panes.map((p) => (p.agentId !== null && !known.has(p.agentId) ? { ...p, agentId: null, lock: null } : p));
  return { ...layout, panes };
}

/** In storage, a leaf is its pane's index, because pane keys last one run. */
type SavedNode = number | { direction: Direction; children: SavedNode[]; sizes: number[] };

function saveNode(node: LayoutNode, indexOf: (paneId: string) => number): SavedNode {
  if (isLeaf(node)) return indexOf(node.paneId);
  return { direction: node.direction, children: node.children.map((child) => saveNode(child, indexOf)), sizes: node.sizes };
}

/** What is persisted: pane contents, not their (per-run) keys. */
export function serializeLayout(layout: Layout): string {
  const ids = layout.panes.map((p) => p.id);
  return JSON.stringify({
    root: saveNode(layout.root, (id) => ids.indexOf(id)),
    panes: layout.panes.map((p) => p.agentId),
    focused: layout.focused,
    lastSplit: saveNode(layout.lastSplit, () => 0),
    locks: layout.panes.flatMap((p, pane) => (p.lock ? [{ pane, ...p.lock }] : [])),
    recent: layout.recent.map((id) => ids.indexOf(id)).filter((i) => i >= 0),
  });
}

/** Reads a saved tree, or null if it is malformed. `leaf` turns a saved leaf into a pane ID. */
function parseNode(value: unknown, leaf: (saved: number) => string | null): LayoutNode | null {
  if (typeof value === "number") {
    const paneId = leaf(value);
    return paneId === null ? null : { paneId };
  }
  if (!value || typeof value !== "object") return null;
  const v = value as Record<string, unknown>;
  if ((v.direction !== "row" && v.direction !== "column") || !Array.isArray(v.children) || !Array.isArray(v.sizes)) return null;
  if (v.children.length < 2 || v.sizes.length !== v.children.length) return null;
  if (!v.sizes.every((size) => typeof size === "number" && Number.isFinite(size) && size > 0)) return null;
  const children = v.children.map((child) => parseNode(child, leaf));
  if (children.some((child) => child === null)) return null;
  return tidy({ direction: v.direction, children: children as LayoutNode[], sizes: v.sizes as number[] });
}

/** A tree from the columns, rows and 2×2 grid that versions before docking saved. */
function legacyTree(arrangement: unknown, ids: string[]): LayoutNode {
  const leafs = ids.map((paneId): LayoutNode => ({ paneId }));
  if (leafs.length === 1) return leafs[0] as LayoutNode;
  if (arrangement === "grid" && leafs.length === MAX_PANES) {
    return evenSplit("column", [evenSplit("row", leafs.slice(0, 2)), evenSplit("row", leafs.slice(2))]);
  }
  return evenSplit(arrangement === "rows" ? "column" : "row", leafs);
}

function parseLastSplit(value: unknown): LayoutNode {
  const v = (value ?? {}) as Record<string, unknown>;
  let tree: LayoutNode | null;
  if (typeof v.count === "number") {
    const count = Math.floor(v.count);
    tree = count >= 2 && count <= MAX_PANES ? legacyTree(v.arrangement, Array.from({ length: count }, newId)) : null;
  } else {
    tree = parseNode(value, newId);
  }
  if (!tree || isLeaf(tree) || leaves(tree).length > MAX_PANES) return twoColumns();
  return tree;
}

/** Restores a saved layout, falling back to defaults for anything malformed. */
export function parseLayout(saved: string | null, legacyAgentId: string | null): Layout {
  try {
    const value: unknown = JSON.parse(saved ?? "null");
    if (!value || typeof value !== "object") return singleLayout(legacyAgentId);
    const v = value as Record<string, unknown>;
    const ids = Array.isArray(v.panes) ? v.panes : [];
    const panes = ids
      .slice(0, MAX_PANES)
      .map((agentId) => newPane(typeof agentId === "string" ? agentId : null));
    if (panes.length === 0) return singleLayout(legacyAgentId);
    const paneIds = panes.map((p) => p.id);
    const focused = typeof v.focused === "number" && v.focused >= 0 && v.focused < panes.length ? Math.floor(v.focused) : 0;
    const locks = parseLocks(v);
    const recent = Array.isArray(v.recent) ? v.recent : [];
    return keepOneUnlocked({
      root: parseRoot(v, paneIds),
      panes: panes.map((p, i) => {
        const lock = locks.get(i);
        if (!lock || p.agentId === null) return p;
        // An agent lock always names the pane's own agent.
        return { ...p, lock: lock.scope === "agent" ? { scope: "agent", id: p.agentId } : lock };
      }),
      focused,
      lastSplit: parseLastSplit(v.lastSplit),
      recent: recent.flatMap((i) => (typeof i === "number" && paneIds[i] !== undefined ? [paneIds[i]] : [])),
    });
  } catch {
    return singleLayout(legacyAgentId);
  }
}

/** Saved locks by pane index. Versions before scoped locks saved `locked`, the indices of agent locks. */
function parseLocks(saved: Record<string, unknown>): Map<number, PaneLock> {
  const locks = new Map<number, PaneLock>();
  if (Array.isArray(saved.locks)) {
    for (const entry of saved.locks as unknown[]) {
      if (!entry || typeof entry !== "object") continue;
      const { pane, scope, id } = entry as Record<string, unknown>;
      if (typeof pane === "number" && typeof id === "string" && LOCK_SCOPES.includes(scope as LockScope)) {
        locks.set(pane, { scope: scope as LockScope, id });
      }
    }
  } else if (Array.isArray(saved.locked)) {
    for (const pane of saved.locked as unknown[]) if (typeof pane === "number") locks.set(pane, { scope: "agent", id: "" });
  }
  return locks;
}

/** The saved tree if it places every pane exactly once; otherwise the older arrangement, or columns. */
function parseRoot(saved: Record<string, unknown>, paneIds: string[]): LayoutNode {
  const seen = new Set<number>();
  const root = parseNode(saved.root, (index) => {
    if (seen.has(index) || paneIds[index] === undefined) return null;
    seen.add(index);
    return paneIds[index] as string;
  });
  return root && seen.size === paneIds.length ? root : legacyTree(saved.arrangement, paneIds);
}
