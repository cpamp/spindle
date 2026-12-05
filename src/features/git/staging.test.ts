import { describe, expect, it } from "vitest";
import type { FileChange } from "../../services/git";
import { applyOverlays, netPaths, toUnstaged, type Lists } from "./staging";

const file = (path: string, status = "M", originalPath: string | null = null): FileChange => ({
  status,
  path,
  originalPath,
  added: 1,
  deleted: 1,
  binary: false,
});
const paths = (lists: Lists) => ({ staged: lists.staged.map((f) => `${f.status} ${f.path}`), unstaged: lists.unstaged.map((f) => `${f.status} ${f.path}`) });

const snapshot: Lists = {
  staged: [file("both"), file("renamed", "R", "old")],
  unstaged: [file("a.txt"), file("both"), file("conflict", "U"), file("new.txt", "?")],
};

describe("applyOverlays", () => {
  it("moves a staged file over at once, joining a partly staged one", () => {
    const lists = applyOverlays(snapshot, [
      { op: "stage", file: file("new.txt", "?"), lines: false, epoch: 1 },
      { op: "stage", file: file("both"), lines: false, epoch: 2 },
    ], null);
    expect(paths(lists)).toEqual({
      staged: ["M both", "A new.txt", "R renamed"],
      unstaged: ["M a.txt", "U conflict"],
    });
  });

  it("splits an unstaged rename into a deletion and a new file", () => {
    const lists = applyOverlays(snapshot, [{ op: "unstage", file: file("renamed", "R", "old"), lines: false, epoch: 1 }], null);
    expect(paths(lists).unstaged).toEqual(["M a.txt", "M both", "U conflict", "? new.txt", "D old", "? renamed"]);
    expect(paths(lists).staged).toEqual(["M both"]);
  });

  it("leaves a file on both sides when only some lines moved", () => {
    const lists = applyOverlays(snapshot, [{ op: "stage", file: file("a.txt"), lines: true, epoch: 1 }], null);
    expect(paths(lists).staged).toContain("M a.txt");
    expect(paths(lists).unstaged).toContain("M a.txt");
  });

  it("applies clicks in order, so the last one on a file wins", () => {
    const lists = applyOverlays(snapshot, [
      { op: "unstage", file: file("a.txt"), lines: false, epoch: 3 },
      { op: "stage", file: file("a.txt"), lines: false, epoch: 1 },
    ], null);
    expect(paths(lists).unstaged).toContain("M a.txt");
    expect(paths(lists).staged).not.toContain("M a.txt");
  });

  it("stages all but conflicts, and unstages all", () => {
    expect(paths(applyOverlays(snapshot, [], { op: "stage", epoch: 1 }))).toEqual({
      staged: ["M a.txt", "M both", "A new.txt", "R renamed"],
      unstaged: ["U conflict"],
    });
    const lists = applyOverlays(snapshot, [{ op: "stage", file: file("a.txt"), lines: false, epoch: 2 }], { op: "unstage", epoch: 1 });
    expect(paths(lists).staged).toEqual(["M a.txt"]);
  });
});

describe("toUnstaged", () => {
  it("makes an added file untracked", () => {
    expect(toUnstaged(file("x", "A")).map((f) => f.status)).toEqual(["?"]);
    expect(toUnstaged(file("x", "D")).map((f) => f.status)).toEqual(["D"]);
  });
});

describe("netPaths", () => {
  it("makes one call each way, the last click on a path winning", () => {
    expect(netPaths([
      { op: "stage", paths: ["a", "b"] },
      { op: "unstage", paths: ["a"] },
      { op: "stage", paths: ["c", "old"] },
    ])).toEqual({ stage: ["b", "c", "old"], unstage: ["a"] });
  });
});
