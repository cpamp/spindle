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
  focusPane,
  lockFor,
  setLock,
  type AgentPlace,
  type LockScope,
  selectionTarget,
  toggleLock,
  trackFocus,
  upgradeProjectLocks,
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
      expect(l.panes.map((p) => !!p.lock)).toEqual([true, true, false]);
      // Unlocking is always allowed, which frees another pane to lock.
      l = toggleLock(l, 0);
      expect(canLock(l, 2)).toBe(true);
      // Neither a lone pane nor an empty one can lock.
      expect(toggleLock(singleLayout("a"), 0).panes[0]?.lock).toBeNull();
      expect(canLock(columns(null, 2), 1)).toBe(false);
    });

    it("unlocks the most recently used pane when the only unlocked one closes", () => {
      let l = toggleLock(toggleLock(three(), 0), 1);
      l = closePane(l, 2);
      expect(l.panes.map((p) => [p.agentId, !!p.lock])).toEqual([["a", true], ["b", false]]);
    });

    it("unlocks a lone pane and a pane whose agent is deleted", () => {
      const l = toggleLock(three(), 2);
      expect(toggleSplit(l).panes[0]?.lock).toBeNull();
      expect(forgetMissingAgents(l, new Set(["a", "b"])).panes[2]).toMatchObject({ agentId: null, lock: null });
    });

    it("saves locks and recency", () => {
      const l = toggleLock(three(), 2);
      const restored = parseLayout(serializeLayout(l), null);
      expect(restored.panes.map((p) => !!p.lock)).toEqual([false, false, true]);
      expect(selectionTarget(restored)).toBe(1);
      // Older saves have no locks; a save locking every pane or an empty one is repaired.
      expect(parseLayout(JSON.stringify({ panes: ["a", "b"] }), null).panes.some((p) => !!p.lock)).toBe(false);
      const all = parseLayout(JSON.stringify({ panes: ["a", "b"], locked: [0, 1], recent: [1, 0] }), null);
      expect(all.panes.map((p) => !!p.lock)).toEqual([true, false]);
      expect(parseLayout(JSON.stringify({ panes: ["a", null], locked: [1] }), null).panes[1]?.lock).toEqual(null);
      // Older saves' `locked` means locked to the agent.
      expect(all.panes[0]?.lock).toEqual({ scope: "agent", id: "a" });
    });
  });

  describe("scoped locks", () => {
    // a and b share workspace w1 of repo r1, in feature f1; c is in r1's w2, outside any feature;
    // d is in feature f1 too, but in repo r2's w3; all of them are in project p1. x is in another
    // project; f runs in f1's own folder, which has no repo.
    const places: Record<string, AgentPlace> = {
      a: { agent: "a", workspace: "w1", feature: "f1", repo: "r1", project: "p1" },
      b: { agent: "b", workspace: "w1", feature: "f1", repo: "r1", project: "p1" },
      c: { agent: "c", workspace: "w2", feature: null, repo: "r1", project: "p1" },
      d: { agent: "d", workspace: "w3", feature: "f1", repo: "r2", project: "p1" },
      x: { agent: "x", workspace: "w9", feature: null, repo: "r9", project: "p2" },
      f: { agent: "f", workspace: "wf", feature: "f1", repo: null, project: "p1" },
    };
    const placeOf = (id: string) => places[id];
    /** Panes showing a and x, with a's pane focused and locked at `scope`. */
    const lockedTo = (scope: LockScope): Layout => {
      const l = trackFocus(showAgent(trackFocus(showAgent(columns(null, 2), "x")), "a"));
      const pane = l.panes.findIndex((p) => p.agentId === "a");
      return setLock(focusPane(l, pane), pane, lockFor(places.a as AgentPlace, scope));
    };

    it("lets in only agents inside the lock, sending others to an unlocked pane", () => {
      const cases: [LockScope, string[], string[]][] = [
        ["agent", [], ["b", "c", "d", "f"]],
        ["workspace", ["b"], ["c", "d", "f"]],
        ["feature", ["b", "d", "f"], ["c"]],
        ["repo", ["b", "c"], ["d", "f"]],
        ["project", ["b", "c", "d", "f"], []],
      ];
      for (const [scope, inside, outside] of cases) {
        const l = lockedTo(scope);
        const locked = l.focused;
        for (const id of inside) expect(showAgent(l, id, placeOf).panes[locked]?.agentId, `${scope} admits ${id}`).toBe(id);
        for (const id of [...outside, "x2"]) {
          const next = showAgent(l, id, placeOf);
          expect(next.panes[locked]?.agentId, `${scope} refuses ${id}`).toBe("a");
          expect(next.panes[next.focused]?.agentId).toBe(id);
        }
        // The lock stays put when another agent inside it takes the pane.
        expect(showAgent(l, inside[0] ?? "a", placeOf).panes[locked]?.lock).toEqual(l.panes[locked]?.lock);
      }
    });

    it("claims agents inside its scope even when another pane is focused", () => {
      const l = lockedTo("workspace");
      const locked = l.focused;
      const elsewhere = focusPane(l, 1 - locked);
      const next = showAgent(elsewhere, "b", placeOf);
      expect(next.panes[locked]?.agentId).toBe("b");
      expect(next.focused).toBe(locked);
      // Agents outside it still go to the focused, unlocked pane.
      expect(showAgent(elsewhere, "c", placeOf).panes[1 - locked]?.agentId).toBe("c");
    });

    it("prefers the narrowest scope that contains the agent", () => {
      // Three panes: a locked to its project, b locked to its workspace, and an unlocked one focused.
      const three = columns(null, 3);
      let l: Layout = { ...three, panes: three.panes.map((p, i) => ({ ...p, agentId: ["a", "b", "x"][i] ?? null })) };
      const [pa, pb] = [0, 1];
      l = setLock(l, pa, lockFor(places.a as AgentPlace, "project"));
      l = setLock(l, pb, lockFor(places.b as AgentPlace, "workspace"));
      l = focusPane(l, 2);
      expect(selectionTarget(l, "b2", (id) => (id === "b2" ? { ...(places.b as AgentPlace), agent: "b2" } : placeOf(id)))).toBe(pb);
      expect(selectionTarget(l, "c", placeOf)).toBe(pa);
      expect(selectionTarget(l, "x2", placeOf)).toBe(l.focused);
    });

    it("can't lock to a feature the workspace isn't in, or a repo a feature folder lacks", () => {
      expect(lockFor(places.c as AgentPlace, "feature")).toBeNull();
      expect(lockFor(places.f as AgentPlace, "repo")).toBeNull();
      expect(lockFor({ ...(places.c as AgentPlace), project: null }, "project")).toBeNull();
      expect(lockFor(places.c as AgentPlace, "project")).toEqual({ scope: "project", id: "p1" });
    });

    it("changes scope on a locked pane even when it's the only other one", () => {
      const l = lockedTo("agent");
      const widened = setLock(l, l.focused, { scope: "project", id: "p1" });
      expect(widened.panes[l.focused]?.lock).toEqual({ scope: "project", id: "p1" });
      expect(setLock(widened, l.focused, null).panes[l.focused]?.lock).toBeNull();
    });

    it("turns locks on old projects, now repos, into repo locks", () => {
      const l = setLock(lockedTo("agent"), 0, { scope: "project", id: "r1" });
      const upgraded = upgradeProjectLocks(l, new Set(["r1"]));
      expect(upgraded.panes[0]?.lock).toEqual({ scope: "repo", id: "r1" });
      expect(upgradeProjectLocks(upgraded, new Set(["r1"]))).toBe(upgraded);
      expect(upgradeProjectLocks(l, new Set(["other"]))).toBe(l);
    });

    it("saves the scope", () => {
      const l = lockedTo("feature");
      expect(parseLayout(serializeLayout(l), null).panes[l.focused]?.lock).toEqual({ scope: "feature", id: "f1" });
      const bad = JSON.stringify({ panes: ["a", "b"], locks: [{ pane: 0, scope: "galaxy", id: "z" }] });
      expect(parseLayout(bad, null).panes[0]?.lock).toBeNull();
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
