import { describe, expect, it } from "vitest";
import type { FileChange } from "../../services/git";
import { canStage, isStaged, pathsOf, runningMessage, stagedCount } from "./actions";

const file = (change: Partial<FileChange>): FileChange => ({
  status: "M",
  path: "a.txt",
  originalPath: null,
  added: 1,
  deleted: 0,
  binary: false,
  staged: "none",
  ...change,
});

describe("isStaged", () => {
  it("makes clicking a partly staged file stage the rest", () => {
    expect(isStaged(file({ staged: "all" }))).toBe(true);
    expect(isStaged(file({ staged: "some" }))).toBe(false);
    expect(isStaged(file({ staged: "none" }))).toBe(false);
  });
});

describe("canStage", () => {
  it("refuses a conflict, which staging would mark as resolved", () => {
    expect(canStage(file({ status: "U" }))).toBe(false);
    expect(canStage(file({ status: "?" }))).toBe(true);
  });
});

describe("pathsOf", () => {
  it("sends both names of a rename", () => {
    expect(pathsOf(file({}))).toEqual(["a.txt"]);
    expect(pathsOf(file({ status: "R", path: "new", originalPath: "old" }))).toEqual(["new", "old"]);
  });
});

describe("stagedCount", () => {
  it("counts in words", () => {
    expect(stagedCount(0)).toBe("Nothing staged");
    expect(stagedCount(1)).toBe("1 file staged");
    expect(stagedCount(3)).toBe("3 files staged");
  });
});

describe("runningMessage", () => {
  it("names who is running", () => {
    expect(runningMessage(["claude-1"])).toBe("claude-1 is running in this work tree. Switching changes files underneath it.");
    expect(runningMessage(["a", "b"])).toBe("a and b are running in this work tree. Switching changes files underneath them.");
    expect(runningMessage(["a", "b", "c"])).toContain("a, b and c are running");
    expect(runningMessage(["claude-1"], "Pulling")).toBe("claude-1 is running in this work tree. Pulling changes files underneath it.");
  });
});
