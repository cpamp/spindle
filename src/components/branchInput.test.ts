import { describe, expect, it } from "vitest";
import { filterBranches, resolveBranch } from "./branchInput";

const branches = ["develop", "feature/Login", "main"];

describe("filterBranches", () => {
  it("matches anywhere in the name, ignoring case", () => {
    expect(filterBranches(branches, "LOG")).toEqual(["feature/Login"]);
    expect(filterBranches(branches, "e")).toEqual(["develop", "feature/Login"]);
  });

  it("lists everything for a blank query", () => {
    expect(filterBranches(branches, "  ")).toEqual(branches);
  });

  it("finds nothing when nothing matches", () => {
    expect(filterBranches(branches, "nope")).toEqual([]);
  });
});

describe("resolveBranch", () => {
  it("accepts a branch name, correcting its case", () => {
    expect(resolveBranch(branches, " develop ", "main")).toBe("develop");
    expect(resolveBranch(branches, "FEATURE/login", "main")).toBe("feature/Login");
  });

  it("prefers the exact name when two differ only by case", () => {
    expect(resolveBranch(["Fix", "fix"], "fix", "")).toBe("fix");
  });

  it("clears when the text is emptied", () => {
    expect(resolveBranch(branches, "  ", "main")).toBe("");
  });

  it("keeps the previous value for anything else", () => {
    expect(resolveBranch(branches, "mai", "develop")).toBe("develop");
  });
});
