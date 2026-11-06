import { describe, expect, it } from "vitest";
import {
  closePane,
  cyclePane,
  focusedAgent,
  forgetMissingAgents,
  isLeaf,
  leaves,
  measure,
  moveDivider,
  canLock,
  selectionTarget,
  toggleLock,
  trackFocus,
  parseLayout,
  serializeLayout,
  showAgent,
  singleLayout,
  splitFocused,
  toggleSplit,
  type Layout,
  type Split,
} from "./layout";

const agents = (layout: Layout) => layout.panes.map((p) => p.agentId);
const columns = (agentId: string | null, count: number): Layout => {
  let l = singleLayout(agentId);
  for (let i = 1; i < count; i++) l = splitFocused(l, "right");
  return { ...l, focused: 0 };
};

describe("pane layout", () => {
  it("shows agents in the focused pane, focusing a pane that already shows one", () => {
    let l = columns("a", 2);
    expect(agents(l)).toEqual(["a", null]);
    l = showAgent(cyclePane(l, 1), "b");
    expect(agents(l)).toEqual(["a", "b"]);
    expect(focusedAgent(l)).toBe("b");
    // "a" is visible in pane 0: focus moves there instead of opening a second view.
    l = showAgent(l, "a");
    expect(l.focused).toBe(0);
    expect(agents(l)).toEqual(["a", "b"]);
  });

  it("splits beside the focused pane, keeps pane identity, and stops at four", () => {
    const first = singleLayout("a");
    const firstId = first.panes[0]?.id;
    const l = splitFocused(first, "bottom");
    expect(l.focused).toBe(1);
    expect(l.panes[0]?.id).toBe(firstId);
    expect((l.root as Split).direction).toBe("column");
    const full = splitFocused(splitFocused(l, "right"), "right");
    expect(full.panes).toHaveLength(4);
    expect(splitFocused(full, "right")).toBe(full);
  });

  it("toggles between a single pane and the last split, keeping the pane's place", () => {
    let l = showAgent(splitFocused(columns("a", 2), "bottom"), "c"); // (a over c) | empty
    const place = leaves(l.root).indexOf(l.panes[l.focused]?.id ?? "");
    l = toggleSplit(l);
    expect(agents(l)).toEqual(["c"]);
    expect(isLeaf(l.root)).toBe(true);
    l = toggleSplit(l);
    expect(l.panes).toHaveLength(3);
    expect(focusedAgent(l)).toBe("c");
    expect(leaves(l.root).indexOf(l.panes[0]?.id ?? "")).toBe(place);
    // Default split for a fresh layout: two side by side.
    expect((toggleSplit(singleLayout()).root as Split).direction).toBe("row");
  });

  it("cycles pane focus in screen order with wrap-around", () => {
    const l = columns(null, 3);
    expect(cyclePane(l, -1).focused).toBe(2);
    expect(cyclePane(cyclePane(l, 1), 1).focused).toBe(2);
    expect(cyclePane(l, 3).focused).toBe(0);
    // A pane opened last but placed first on screen comes first.
    const placed = splitFocused(singleLayout("a"), "left");
    expect(cyclePane(placed, 1).focused).toBe(0);
  });

  it("closes panes and adjusts focus; the last pane is emptied instead", () => {
    let l = showAgent(cyclePane(columns("a", 4), 3), "d");
    l = closePane(l, 1);
    expect(agents(l)).toEqual(["a", null, "d"]);
    expect(focusedAgent(l)).toBe("d");
    expect(leaves(l.root)).toEqual(l.panes.map((p) => p.id));
    l = closePane(closePane(l, 2), 1);
    expect(agents(l)).toEqual(["a"]);
    expect(isLeaf(l.root)).toBe(true);
    expect(closePane(l, 0).panes).toHaveLength(1);
    expect(focusedAgent(closePane(l, 0))).toBeNull();
  });

  it("gives a closed pane's room to its neighbours and collapses emptied splits", () => {
    let l = splitFocused(columns("a", 2), "bottom"); // a | (b over new)
    l = closePane(l, 2);
    const root = l.root as Split;
    expect(root.children.every(isLeaf)).toBe(true);
    expect(root.sizes.reduce((sum, size) => sum + size)).toBeCloseTo(1);
  });

  it("empties panes whose agent was deleted", () => {
    const l = showAgent(cyclePane(columns("a", 2), 1), "gone");
    expect(agents(forgetMissingAgents(l, new Set(["a"])))).toEqual(["a", null]);
    expect(forgetMissingAgents(l, new Set(["a", "gone"]))).toBe(l);
  });

  describe("locks", () => {
    /** Three panes showing a, b and c, with each focused in turn so c is the most recent. */
    const three = (): Layout => {
      let l = showAgent(columns("a", 3), "a");
      l = trackFocus(showAgent(trackFocus(cyclePane(l, 1)), "b"));
      return trackFocus(showAgent(trackFocus(cyclePane(l, 1)), "c"));
    };

    it("sends a selected agent to the focused pane, or else the last used unlocked one", () => {
      let l = three();
      expect(l.focused).toBe(2);
      l = toggleLock(l, 2); // c is locked and focused; b was used most recently before it
      expect(selectionTarget(l)).toBe(1);
      l = showAgent(l, "x");
      expect(agents(l)).toEqual(["a", "x", "c"]);
      expect(l.focused).toBe(1);
    });

    it("still focuses a locked pane already showing the agent, without changing it", () => {
      const l = toggleLock(three(), 2);
      const shown = showAgent(trackFocus(cyclePane(l, 1)), "c");
      expect(agents(shown)).toEqual(["a", "b", "c"]);
      expect(shown.focused).toBe(2);
    });

    it("always leaves one pane unlocked", () => {
      let l = toggleLock(toggleLock(three(), 0), 1);
      expect(canLock(l, 2)).toBe(false);
      expect(toggleLock(l, 2)).toBe(l);
      expect(l.panes.map((p) => p.locked)).toEqual([true, true, false]);
      // Unlocking is always allowed, which frees another pane to lock.
      l = toggleLock(l, 0);
      expect(canLock(l, 2)).toBe(true);
      // Neither a lone pane nor an empty one can lock.
      expect(toggleLock(singleLayout("a"), 0).panes[0]?.locked).toBe(false);
      expect(canLock(columns(null, 2), 1)).toBe(false);
    });

    it("unlocks the most recently used pane when the only unlocked one closes", () => {
      let l = toggleLock(toggleLock(three(), 0), 1);
      l = closePane(l, 2);
      expect(l.panes.map((p) => [p.agentId, p.locked])).toEqual([["a", true], ["b", false]]);
    });

    it("unlocks a lone pane and a pane whose agent is deleted", () => {
      const l = toggleLock(three(), 2);
      expect(toggleSplit(l).panes[0]?.locked).toBe(false);
      expect(forgetMissingAgents(l, new Set(["a", "b"])).panes[2]).toMatchObject({ agentId: null, locked: false });
    });

    it("saves locks and recency", () => {
      const l = toggleLock(three(), 2);
      const restored = parseLayout(serializeLayout(l), null);
      expect(restored.panes.map((p) => p.locked)).toEqual([false, false, true]);
      expect(selectionTarget(restored)).toBe(1);
      // Older saves have no locks; a save locking every pane or an empty one is repaired.
      expect(parseLayout(JSON.stringify({ panes: ["a", "b"] }), null).panes.some((p) => p.locked)).toBe(false);
      const all = parseLayout(JSON.stringify({ panes: ["a", "b"], locked: [0, 1], recent: [1, 0] }), null);
      expect(all.panes.map((p) => p.locked)).toEqual([true, false]);
      expect(parseLayout(JSON.stringify({ panes: ["a", null], locked: [1] }), null).panes[1]?.locked).toBe(false);
    });
  });

  it("measures panes and dividers", () => {
    const l = columns("a", 2);
    const { panes, dividers } = measure(l.root);
    expect(panes[l.panes[1]?.id ?? ""]).toEqual({ x: 0.5, y: 0, w: 0.5, h: 1 });
    expect(dividers).toEqual([{ path: [], index: 1, direction: "row", x: 0.5, y: 0, length: 1, start: 0, extent: 1 }]);
  });

  it("moves a divider, keeping both neighbours usable", () => {
    const l = columns("a", 2);
    expect((moveDivider(l, [], 1, 0.25, 1000).root as Split).sizes).toEqual([0.25, 0.75]);
    expect((moveDivider(l, [], 1, 0, 1000).root as Split).sizes[0]).toBeCloseTo(0.16);
    expect((moveDivider(l, [], 1, 1, 1000).root as Split).sizes[1]).toBeCloseTo(0.16);
    // Too small for two panes: nothing moves.
    expect(moveDivider(l, [], 1, 0.25, 200)).toBe(l);
  });

  it("round-trips through storage and tolerates bad data", () => {
    const l = showAgent(moveDivider(splitFocused(columns("a", 2), "bottom"), [], 1, 0.3, 1000), "c");
    const restored = parseLayout(serializeLayout(l), null);
    expect(agents(restored)).toEqual(["a", null, "c"]);
    expect(restored.focused).toBe(2);
    expect((restored.root as Split).sizes[0]).toBeCloseTo(0.3);
    expect([...leaves(restored.root)].sort()).toEqual(restored.panes.map((p) => p.id).sort());
    expect(leaves(restored.root).map((id) => restored.panes.find((p) => p.id === id)?.agentId)).toEqual(["a", "c", null]);
    expect(leaves(restored.lastSplit)).toHaveLength(3);

    // Older versions only remembered the selected agent.
    expect(agents(parseLayout(null, "legacy"))).toEqual(["legacy"]);
    expect(agents(parseLayout("not json", "x"))).toEqual(["x"]);
    expect(parseLayout(JSON.stringify({ panes: [1, 2, 3, 4, 5, 6] }), null).panes).toHaveLength(4);
    // A Changes pane saved before reviews moved out of the grid comes back empty.
    expect(agents(parseLayout(JSON.stringify({ panes: ["a", { changes: "w" }] }), null))).toEqual(["a", null]);
    // A tree that loses or repeats a pane falls back to columns.
    for (const root of [0, { direction: "row", children: [0, 0], sizes: [0.5, 0.5] }, { direction: "row", children: [0, 1], sizes: [0.5] }]) {
      const bad = parseLayout(JSON.stringify({ root, panes: ["a", "b"] }), null);
      expect((bad.root as Split).direction).toBe("row");
      expect(leaves(bad.root)).toEqual(bad.panes.map((p) => p.id));
    }
  });

  it("reads layouts saved before docking", () => {
    const grid = parseLayout(JSON.stringify({ arrangement: "grid", panes: ["a", "b", "c", "d"], focused: 2, lastSplit: { arrangement: "grid", count: 4 } }), null);
    const root = grid.root as Split;
    expect(root.direction).toBe("column");
    expect(root.children.map((c) => (c as Split).direction)).toEqual(["row", "row"]);
    expect(grid.focused).toBe(2);
    expect(leaves(grid.lastSplit)).toHaveLength(4);

    const odd = parseLayout(JSON.stringify({ arrangement: "grid", panes: ["a", 3, null], focused: 7, lastSplit: { arrangement: "grid", count: 2 } }), null);
    expect(agents(odd)).toEqual(["a", null, null]);
    expect((odd.root as Split).direction).toBe("row");
    expect(odd.focused).toBe(0);
    expect((odd.lastSplit as Split).direction).toBe("row");

    const rows = parseLayout(JSON.stringify({ arrangement: "rows", panes: ["a", "b"], focused: 0, lastSplit: { arrangement: "rows", count: 3 } }), null);
    expect((rows.root as Split).direction).toBe("column");
    expect(leaves(rows.lastSplit)).toHaveLength(3);
  });
});
