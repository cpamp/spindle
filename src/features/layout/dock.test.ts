import { describe, expect, it } from "vitest";
import { applyDrop, canAddPane, centerLocked, dropPreview, dropTargetAt, type DockSource, type DropTarget } from "./dock";
import { closePane, setLock, toggleLock, isLeaf, leaves, measure, showAgent, singleLayout, splitFocused, type Layout, type LayoutNode, type Split } from "./layout";

/** The tree with agents for leaves: `row(a, column(b, c))`. */
function draw(layout: Layout, node: LayoutNode = layout.root): string {
  if (isLeaf(node)) return layout.panes.find((p) => p.id === node.paneId)?.agentId ?? "_";
  return `${node.direction}(${node.children.map((child) => draw(layout, child)).join(", ")})`;
}

/** Side by side, one pane per agent. */
function columns(...agents: string[]): Layout {
  let l = singleLayout(agents[0]);
  for (const agent of agents.slice(1)) l = showAgent(splitFocused(l, "right"), agent);
  return { ...l, focused: 0 };
}

const paneOf = (l: Layout, agentId: string): string => l.panes.find((p) => p.agentId === agentId)?.id ?? "";
const fromPane = (l: Layout, agentId: string): DockSource => ({ kind: "pane", paneId: paneOf(l, agentId) });
const fromSidebar = (agentId: string): DockSource => ({ kind: "agent", agentId });
const sizes = (l: Layout) => (l.root as Split).sizes;

describe("dropping an agent from the sidebar", () => {
  it("between two columns makes three equal columns", () => {
    const l = applyDrop(columns("a", "b"), fromSidebar("x"), { kind: "between", path: [], index: 1 });
    expect(draw(l)).toBe("row(a, x, b)");
    sizes(l).forEach((size) => expect(size).toBeCloseTo(1 / 3));
    expect(l.panes[l.focused]?.agentId).toBe("x");
  });

  it("on the bottom edge makes two columns over one full-width row", () => {
    const l = applyDrop(columns("a", "b"), fromSidebar("x"), { kind: "root", side: "bottom" });
    expect(draw(l)).toBe("column(row(a, b), x)");
    expect(measure(l.root).panes[paneOf(l, "x")]).toEqual({ x: 0, y: 0.5, w: 1, h: 0.5 });
  });

  it("on a pane's edge shares only that pane's room", () => {
    const l = columns("a", "b");
    expect(draw(applyDrop(l, fromSidebar("x"), { kind: "edge", paneId: paneOf(l, "a"), side: "bottom" }))).toBe("row(column(a, x), b)");
    const beside = applyDrop(l, fromSidebar("x"), { kind: "edge", paneId: paneOf(l, "a"), side: "right" });
    expect(draw(beside)).toBe("row(a, x, b)");
    expect(sizes(beside)).toEqual([0.25, 0.25, 0.5]);
  });

  it("on a pane's centre replaces what it shows", () => {
    const l = columns("a", "b");
    const next = applyDrop(l, fromSidebar("x"), { kind: "center", paneId: paneOf(l, "b") });
    expect(draw(next)).toBe("row(a, x)");
    expect(next.panes[1]?.id).toBe(l.panes[1]?.id);
    expect(next.focused).toBe(1);
  });

  it("moves the pane if the agent is already showing", () => {
    const l = columns("a", "b", "c");
    const next = applyDrop(l, fromSidebar("a"), { kind: "root", side: "bottom" });
    expect(draw(next)).toBe("column(row(b, c), a)");
    expect(next.panes).toHaveLength(3);
  });

  it("can only replace once there are four panes", () => {
    const full = columns("a", "b", "c", "d");
    expect(canAddPane(full, fromSidebar("x"))).toBe(false);
    expect(applyDrop(full, fromSidebar("x"), { kind: "root", side: "left" })).toBe(full);
    expect(applyDrop(full, fromSidebar("x"), { kind: "between", path: [], index: 1 })).toBe(full);
    // Only the pane's centre is on offer, even at its edge.
    expect(dropTargetAt(full, fromSidebar("x"), 5, 500, 1000, 1000)).toEqual({ kind: "center", paneId: paneOf(full, "a") });
  });
});

describe("dropping a pane", () => {
  it("swaps by moving the panes, not their agents, so terminals aren't re-created", () => {
    const l = columns("a", "b", "c");
    const next = applyDrop(l, fromPane(l, "a"), { kind: "center", paneId: paneOf(l, "c") });
    expect(draw(next)).toBe("row(c, b, a)");
    expect(next.panes).toEqual(l.panes);
    expect(next.panes[next.focused]?.agentId).toBe("a");
  });

  it("rearranges four panes, keeps the pane list and collapses the split it left", () => {
    const l = columns("a", "b", "c", "d");
    expect(canAddPane(l, fromPane(l, "a"))).toBe(true);
    const next = applyDrop(l, fromPane(l, "d"), { kind: "edge", paneId: paneOf(l, "a"), side: "bottom" });
    expect(draw(next)).toBe("row(column(a, d), b, c)");
    expect(next.panes).toEqual(l.panes);
    const back = applyDrop(next, fromPane(next, "a"), { kind: "root", side: "right" });
    expect(draw(back)).toBe("row(d, b, c, a)");
  });

  it("uses a between target's path from before the move", () => {
    const l = columns("a", "b", "c");
    const next = applyDrop(l, fromPane(l, "a"), { kind: "between", path: [], index: 2 });
    expect(draw(next)).toBe("row(b, a, c)");
  });

  it("does nothing when it would land where it is", () => {
    const l = columns("a", "b", "c");
    expect(applyDrop(l, fromPane(l, "b"), { kind: "between", path: [], index: 1 })).toBe(l);
    expect(applyDrop(l, fromPane(l, "b"), { kind: "edge", paneId: paneOf(l, "a"), side: "right" })).toBe(l);
    expect(applyDrop(l, fromPane(l, "c"), { kind: "root", side: "right" })).toBe(l);
    expect(applyDrop(l, fromPane(l, "b"), { kind: "edge", paneId: paneOf(l, "b"), side: "left" })).toBe(l);
    expect(dropPreview(l, fromPane(l, "b"), { kind: "between", path: [], index: 1 })).toBeNull();
  });

  it("ignores a target or source that has gone during the drag", () => {
    const l = columns("a", "b");
    const gone = paneOf(l, "b");
    const smaller = closePane(l, 1);
    expect(applyDrop(smaller, fromPane(l, "a"), { kind: "center", paneId: gone })).toBe(smaller);
    expect(applyDrop(smaller, { kind: "pane", paneId: gone }, { kind: "root", side: "left" })).toBe(smaller);
    expect(applyDrop(smaller, fromSidebar("x"), { kind: "between", path: [], index: 1 })).toBe(smaller);
  });

  it("keeps every pane placed exactly once", () => {
    const l = columns("a", "b", "c", "d");
    const targets: DropTarget[] = [
      { kind: "center", paneId: paneOf(l, "b") },
      { kind: "edge", paneId: paneOf(l, "c"), side: "top" },
      { kind: "between", path: [], index: 3 },
      { kind: "root", side: "top" },
    ];
    for (const target of targets) {
      const next = applyDrop(l, fromPane(l, "a"), target);
      expect(leaves(next.root).sort()).toEqual(l.panes.map((p) => p.id).sort());
    }
  });
});

describe("a locked pane", () => {
  const locked = () => toggleLock(columns("a", "b"), 1);

  it("can't be replaced or swapped with", () => {
    const l = locked();
    const middle = { kind: "center", paneId: paneOf(l, "b") } as const;
    expect(applyDrop(l, fromSidebar("x"), middle)).toBe(l);
    expect(applyDrop(l, fromPane(l, "a"), middle)).toBe(l);
    expect(applyDrop(l, fromSidebar("a"), middle)).toBe(l);
    expect(dropTargetAt(l, fromSidebar("x"), 750, 400, 1000, 800)).toBeNull();
  });

  it("can have panes docked beside it, keeping its lock", () => {
    const l = locked();
    const next = applyDrop(l, fromSidebar("x"), { kind: "edge", paneId: paneOf(l, "b"), side: "bottom" });
    expect(draw(next)).toBe("row(a, column(b, x))");
    expect(next.panes.find((p) => p.agentId === "b")?.lock?.scope).toBe("agent");
    expect(next.panes.find((p) => p.agentId === "x")?.lock).toBeNull();
  });

  it("can itself move, keeping its lock", () => {
    const l = locked();
    const next = applyDrop(l, fromPane(l, "b"), { kind: "center", paneId: paneOf(l, "a") });
    expect(draw(next)).toBe("row(b, a)");
    expect(next.panes.find((p) => p.agentId === "b")?.lock?.scope).toBe("agent");
  });

  it("offers nothing to a new agent once every pane in view is full", () => {
    const full = toggleLock(columns("a", "b", "c", "d"), 0);
    expect(dropTargetAt(full, fromSidebar("x"), 100, 400, 1000, 800)).toBeNull();
    expect(dropTargetAt(full, fromSidebar("x"), 600, 400, 1000, 800)).toEqual({ kind: "center", paneId: paneOf(full, "b") });
  });

  it("locked to a workspace, takes that workspace's agents from the sidebar but not another pane", () => {
    const placeOf = (id: string) => ({ agent: id, workspace: id.startsWith("w") ? "w1" : "w2", feature: null, repo: "r", project: "p" });
    const l = setLock(columns("a", "w-b"), 1, { scope: "workspace", id: "w1" });
    const middle = { kind: "center", paneId: paneOf(l, "w-b") } as const;
    expect(draw(applyDrop(l, fromSidebar("w-c"), middle, placeOf))).toBe("row(a, w-c)");
    expect(applyDrop(l, fromSidebar("x"), middle, placeOf)).toBe(l);
    expect(applyDrop(l, fromPane(l, "a"), middle, placeOf)).toBe(l);
    expect(centerLocked(l, fromSidebar("w-c"), paneOf(l, "w-b"), placeOf)).toBe(false);
  });
});

describe("the pointer", () => {
  const w = 1000;
  const h = 800;
  const at = (l: Layout, source: DockSource, x: number, y: number) => dropTargetAt(l, source, x, y, w, h);

  it("finds the outer edge, then the boundary between panes, then a pane's zones", () => {
    const l = columns("a", "b");
    const x = fromSidebar("x");
    expect(at(l, x, 500, 795)).toEqual({ kind: "root", side: "bottom" });
    expect(at(l, x, 495, 400)).toEqual({ kind: "between", path: [], index: 1 });
    expect(at(l, x, 250, 400)).toEqual({ kind: "center", paneId: paneOf(l, "a") });
    expect(at(l, x, 250, 700)).toEqual({ kind: "edge", paneId: paneOf(l, "a"), side: "bottom" });
    expect(at(l, x, 400, 400)).toEqual({ kind: "edge", paneId: paneOf(l, "a"), side: "right" });
    expect(at(l, x, 600, 400)).toEqual({ kind: "edge", paneId: paneOf(l, "b"), side: "left" });
  });

  it("finds a boundary only along the panes it separates", () => {
    const l = applyDrop(columns("a", "b"), fromSidebar("x"), { kind: "root", side: "bottom" });
    const y = fromSidebar("y");
    // The a|b boundary stops at the top row; the rows' boundary runs the whole way across.
    expect(at(l, y, 500, 200)).toEqual({ kind: "between", path: [0], index: 1 });
    expect(at(l, y, 500, 600)).toEqual({ kind: "center", paneId: paneOf(l, "x") });
    expect(at(l, y, 500, 400)).toEqual({ kind: "between", path: [], index: 1 });
  });

  it("offers nothing over the dragged pane, on a no-op, or outside the area", () => {
    const l = columns("a", "b");
    expect(at(l, fromPane(l, "a"), 250, 400)).toBeNull();
    expect(at(l, fromPane(l, "a"), 495, 400)).toBeNull();
    expect(at(l, fromSidebar("x"), -5, 400)).toBeNull();
  });

  it("treats a lone pane's sides as its edges", () => {
    const l = singleLayout("a");
    expect(at(l, fromSidebar("x"), 5, 400)).toEqual({ kind: "edge", paneId: paneOf(l, "a"), side: "left" });
  });

  it("lets a lone pane dock against a new empty pane", () => {
    const l = singleLayout("a");
    const source = fromPane(l, "a");
    expect(at(l, source, 500, 400)).toBeNull(); // its middle: nothing to swap with
    const target = at(l, source, 950, 400) as DropTarget;
    expect(target).toEqual({ kind: "edge", paneId: paneOf(l, "a"), side: "right" });
    const next = applyDrop(l, source, target);
    expect(draw(next)).toBe("row(_, a)");
    expect(next.panes[next.focused]?.agentId).toBe("a");
    expect(next.panes[0]?.id).toBe(l.panes[0]?.id);
    expect(dropPreview(l, source, target)).toEqual({ x: 0.5, y: 0, w: 0.5, h: 1 });
    // Its row in the sidebar behaves the same.
    expect(draw(applyDrop(l, fromSidebar("a"), { kind: "edge", paneId: paneOf(l, "a"), side: "top" }))).toBe("column(a, _)");
  });

  it("previews where the agent would land", () => {
    const l = columns("a", "b");
    expect(dropPreview(l, fromSidebar("x"), { kind: "edge", paneId: paneOf(l, "b"), side: "bottom" })).toEqual({ x: 0.5, y: 0.5, w: 0.5, h: 0.5 });
    expect(dropPreview(l, fromSidebar("x"), { kind: "center", paneId: paneOf(l, "b") })).toEqual({ x: 0.5, y: 0, w: 0.5, h: 1 });
    expect(dropPreview(l, fromPane(l, "a"), { kind: "center", paneId: paneOf(l, "b") })).toEqual({ x: 0.5, y: 0, w: 0.5, h: 1 });
  });
});
