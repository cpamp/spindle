// Split view (Spec §9): 1–4 panes, each showing any agent. Pure functions over plain data so
// the rules are unit-tested; `state/ui.svelte.ts` holds the reactive copy and persists it.

/** `columns` = side by side, `rows` = stacked, `grid` = 2×2 (four panes only). */
export type Arrangement = "columns" | "rows" | "grid";

export interface Pane {
  /** Stable key, so a pane's terminal survives other panes opening and closing. */
  id: string;
  agentId: string | null;
}

export interface Layout {
  arrangement: Arrangement;
  panes: Pane[];
  /** Index of the pane that keyboard input and sidebar selection go to. */
  focused: number;
  /** What "toggle split" restores when going back from a single pane. */
  lastSplit: { arrangement: Arrangement; count: number };
}

export const MAX_PANES = 4;

/** A layout preset offered in the toolbar. */
export interface Preset {
  arrangement: Arrangement;
  count: number;
  label: string;
}

export const PRESETS: Preset[] = [
  { arrangement: "columns", count: 1, label: "Single pane" },
  { arrangement: "columns", count: 2, label: "Two panes side by side" },
  { arrangement: "rows", count: 2, label: "Two panes stacked" },
  { arrangement: "columns", count: 3, label: "Three panes side by side" },
  { arrangement: "rows", count: 3, label: "Three panes stacked" },
  { arrangement: "grid", count: 4, label: "Four panes, 2×2" },
];

let nextId = 0;
const newPane = (agentId: string | null = null): Pane => ({ id: `pane-${Date.now().toString(36)}-${nextId++}`, agentId });

export function singleLayout(agentId: string | null = null): Layout {
  return {
    arrangement: "columns",
    panes: [newPane(agentId)],
    focused: 0,
    lastSplit: { arrangement: "columns", count: 2 },
  };
}

export const focusedAgent = (layout: Layout): string | null => layout.panes[layout.focused]?.agentId ?? null;

export const isSplit = (layout: Layout): boolean => layout.panes.length > 1;

export function presetActive(layout: Layout, preset: Preset): boolean {
  return layout.panes.length === preset.count && (preset.count === 1 || layout.arrangement === preset.arrangement);
}

/**
 * Changes the pane count and arrangement. Growing adds empty panes. Shrinking drops empty panes
 * first, then the last ones, but always keeps the focused pane (and so what the user is looking at).
 */
export function arrange(layout: Layout, arrangement: Arrangement, count: number): Layout {
  count = Math.min(MAX_PANES, Math.max(1, Math.round(count)));
  if (arrangement === "grid" && count !== MAX_PANES) arrangement = "columns";
  const focusedId = layout.panes[layout.focused]?.id;
  let panes = [...layout.panes];
  while (panes.length > count) {
    const removable = (p: Pane) => p.id !== focusedId;
    const empty = lastIndex(panes, (p) => p.agentId === null && removable(p));
    const index = empty >= 0 ? empty : lastIndex(panes, removable);
    panes.splice(index, 1);
  }
  while (panes.length < count) panes = [...panes, newPane()];
  const focused = Math.max(0, panes.findIndex((p) => p.id === focusedId));
  return {
    arrangement,
    panes,
    focused,
    lastSplit: count > 1 ? { arrangement, count } : layout.lastSplit,
  };
}

/** Single pane ↔ the last split arrangement used. */
export function toggleSplit(layout: Layout): Layout {
  return isSplit(layout)
    ? arrange(layout, layout.arrangement, 1)
    : arrange(layout, layout.lastSplit.arrangement, layout.lastSplit.count);
}

export function focusPane(layout: Layout, index: number): Layout {
  if (index < 0 || index >= layout.panes.length || index === layout.focused) return layout;
  return { ...layout, focused: index };
}

/** Moves focus to the next (`delta` 1) or previous (-1) pane, wrapping around. */
export function cyclePane(layout: Layout, delta: number): Layout {
  const n = layout.panes.length;
  return focusPane(layout, (((layout.focused + delta) % n) + n) % n);
}

/**
 * Shows an agent. If a pane already shows it, that pane gets focus (one view per session: its
 * PTY has one size). Otherwise it replaces what the focused pane shows.
 */
export function showAgent(layout: Layout, agentId: string | null): Layout {
  if (agentId !== null) {
    const existing = layout.panes.findIndex((p) => p.agentId === agentId);
    if (existing >= 0) return focusPane(layout, existing);
  }
  const panes = layout.panes.map((p, i) => (i === layout.focused ? { ...p, agentId } : p));
  return { ...layout, panes };
}

/** Closes a pane; the last pane can't be closed (it is emptied instead). */
export function closePane(layout: Layout, index: number): Layout {
  if (index < 0 || index >= layout.panes.length) return layout;
  if (layout.panes.length === 1) return { ...layout, panes: layout.panes.map((p) => ({ ...p, agentId: null })) };
  const panes = layout.panes.filter((_, i) => i !== index);
  const focused = index < layout.focused ? layout.focused - 1 : Math.min(layout.focused, panes.length - 1);
  const arrangement = layout.arrangement === "grid" ? "columns" : layout.arrangement;
  return { ...layout, arrangement, panes, focused, lastSplit: panes.length > 1 ? { arrangement, count: panes.length } : layout.lastSplit };
}

/** Empties panes whose agent no longer exists (deleted, or its project removed). */
export function forgetMissingAgents(layout: Layout, known: ReadonlySet<string>): Layout {
  if (layout.panes.every((p) => p.agentId === null || known.has(p.agentId))) return layout;
  const panes = layout.panes.map((p) => (p.agentId !== null && !known.has(p.agentId) ? { ...p, agentId: null } : p));
  return { ...layout, panes };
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
    const arrangement = isArrangement(v.arrangement) ? v.arrangement : "columns";
    const focused = typeof v.focused === "number" && v.focused >= 0 && v.focused < panes.length ? Math.floor(v.focused) : 0;
    const last = (v.lastSplit ?? {}) as Record<string, unknown>;
    const lastCount = typeof last.count === "number" && last.count >= 2 && last.count <= MAX_PANES ? Math.floor(last.count) : 2;
    const lastArrangement = isArrangement(last.arrangement) && (last.arrangement !== "grid" || lastCount === MAX_PANES) ? last.arrangement : "columns";
    return {
      arrangement: arrangement === "grid" && panes.length !== MAX_PANES ? "columns" : arrangement,
      panes,
      focused,
      lastSplit: { arrangement: lastArrangement, count: lastCount },
    };
  } catch {
    return singleLayout(legacyAgentId);
  }
}

/** What is persisted: pane contents, not their (per-run) keys. */
export function serializeLayout(layout: Layout): string {
  return JSON.stringify({
    arrangement: layout.arrangement,
    panes: layout.panes.map((p) => p.agentId),
    focused: layout.focused,
    lastSplit: layout.lastSplit,
  });
}

function lastIndex<T>(items: T[], predicate: (item: T) => boolean): number {
  for (let i = items.length - 1; i >= 0; i--) if (predicate(items[i] as T)) return i;
  return -1;
}

function isArrangement(value: unknown): value is Arrangement {
  return value === "columns" || value === "rows" || value === "grid";
}
