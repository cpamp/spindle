import { describe, expect, it } from "vitest";
import { baseBranch } from "./baseBranch";

describe("baseBranch", () => {
  const repo = { branches: ["develop", "main"], currentBranch: "main" };

  it("prefers the project's default branch", () => {
    expect(baseBranch(repo, "develop")).toBe("develop");
  });

  it("falls back to the checked-out branch without a default", () => {
    expect(baseBranch(repo, null)).toBe("main");
  });

  it("falls back when the default branch no longer exists", () => {
    expect(baseBranch(repo, "deleted")).toBe("main");
  });

  it("leaves the choice empty on a detached HEAD", () => {
    expect(baseBranch({ ...repo, currentBranch: null }, null)).toBe("");
  });
});
