import { describe, expect, it } from "vitest";
import {
  arrange,
  closePane,
  cyclePane,
  focusedAgent,
  forgetMissingAgents,
  parseLayout,
  presetActive,
  PRESETS,
  serializeLayout,
  showAgent,
  singleLayout,
  toggleSplit,
  type Layout,
} from "./layout";

const agents = (layout: Layout) => layout.panes.map((p) => p.agentId);

describe("pane layout", () => {
  it("shows agents in the focused pane, focusing a pane that already shows one", () => {
    let l = arrange(singleLayout("a"), "columns", 2);
    expect(agents(l)).toEqual(["a", null]);
    l = showAgent(cyclePane(l, 1), "b");
    expect(agents(l)).toEqual(["a", "b"]);
    expect(focusedAgent(l)).toBe("b");
    // "a" is visible in pane 0: focus moves there instead of opening a second view.
    l = showAgent(l, "a");
    expect(l.focused).toBe(0);
    expect(agents(l)).toEqual(["a", "b"]);
  });

  it("keeps pane identity when growing and shrinking, and never drops the focused pane", () => {
    let l = arrange(singleLayout("a"), "grid", 4);
    const firstId = l.panes[0]?.id;
    l = showAgent(cyclePane(l, 1), "b");
    l = showAgent(cyclePane(l, 1), "c");
    expect(agents(l)).toEqual(["a", "b", "c", null]);
    // Focus is on "c" (index 2). Shrinking to 2 drops the empty pane, then "b" (not focused).
    l = arrange(l, "rows", 2);
    expect(agents(l)).toEqual(["a", "c"]);
    expect(focusedAgent(l)).toBe("c");
    expect(l.panes[0]?.id).toBe(firstId);
    expect(l.arrangement).toBe("rows");
  });

  it("only uses the grid for four panes", () => {
    expect(arrange(singleLayout(), "grid", 3).arrangement).toBe("columns");
    expect(arrange(singleLayout(), "grid", 4).arrangement).toBe("grid");
    expect(arrange(singleLayout(), "columns", 9).panes).toHaveLength(4);
    expect(arrange(singleLayout(), "columns", 0).panes).toHaveLength(1);
  });

  it("toggles between a single pane and the last split", () => {
    let l = arrange(singleLayout("a"), "rows", 3);
    l = toggleSplit(l);
    expect(l.panes).toHaveLength(1);
    expect(focusedAgent(l)).toBe("a");
    l = toggleSplit(l);
    expect(l.panes).toHaveLength(3);
    expect(l.arrangement).toBe("rows");
    // Default split for a fresh layout: two side by side.
    expect(toggleSplit(singleLayout()).panes).toHaveLength(2);
  });

  it("cycles pane focus with wrap-around", () => {
    const l = arrange(singleLayout(), "columns", 3);
    expect(cyclePane(l, -1).focused).toBe(2);
    expect(cyclePane(cyclePane(l, 1), 1).focused).toBe(2);
    expect(cyclePane(arrange(l, "columns", 3), 3).focused).toBe(0);
  });

  it("closes panes and adjusts focus; the last pane is emptied instead", () => {
    let l = arrange(singleLayout("a"), "grid", 4);
    l = showAgent(cyclePane(l, 3), "d"); // focus pane 3
    l = closePane(l, 1);
    expect(agents(l)).toEqual(["a", null, "d"]);
    expect(focusedAgent(l)).toBe("d");
    expect(l.arrangement).toBe("columns"); // three panes can't be a grid
    l = closePane(closePane(l, 2), 1);
    expect(agents(l)).toEqual(["a"]);
    expect(closePane(l, 0).panes).toHaveLength(1);
    expect(focusedAgent(closePane(l, 0))).toBeNull();
  });

  it("empties panes whose agent was deleted", () => {
    const l = showAgent(cyclePane(arrange(singleLayout("a"), "columns", 2), 1), "gone");
    expect(agents(forgetMissingAgents(l, new Set(["a"])))).toEqual(["a", null]);
    expect(forgetMissingAgents(l, new Set(["a", "gone"]))).toBe(l);
  });

  it("round-trips through storage and tolerates bad data", () => {
    const l = showAgent(cyclePane(arrange(singleLayout("a"), "grid", 4), 2), "c");
    const restored = parseLayout(serializeLayout(l), null);
    expect(agents(restored)).toEqual(["a", null, "c", null]);
    expect(restored.arrangement).toBe("grid");
    expect(restored.focused).toBe(2);
    expect(restored.lastSplit).toEqual({ arrangement: "grid", count: 4 });

    // Older versions only remembered the selected agent.
    expect(agents(parseLayout(null, "legacy"))).toEqual(["legacy"]);
    expect(agents(parseLayout("not json", "x"))).toEqual(["x"]);
    const odd = parseLayout(JSON.stringify({ arrangement: "grid", panes: ["a", 3, null], focused: 7, lastSplit: { arrangement: "grid", count: 2 } }), null);
    expect(agents(odd)).toEqual(["a", null, null]);
    expect(odd.arrangement).toBe("columns");
    expect(odd.focused).toBe(0);
    expect(odd.lastSplit).toEqual({ arrangement: "columns", count: 2 });
    expect(parseLayout(JSON.stringify({ panes: [1, 2, 3, 4, 5, 6] }), null).panes).toHaveLength(4);
    // A Changes pane saved before reviews moved out of the grid comes back empty.
    expect(agents(parseLayout(JSON.stringify({ panes: ["a", { changes: "w" }] }), null))).toEqual(["a", null]);
  });

  it("marks the active preset", () => {
    const l = arrange(singleLayout(), "rows", 2);
    expect(PRESETS.filter((p) => presetActive(l, p)).map((p) => p.label)).toEqual(["Two panes stacked"]);
    expect(PRESETS.filter((p) => presetActive(singleLayout(), p)).map((p) => p.label)).toEqual(["Single pane"]);
  });
});
