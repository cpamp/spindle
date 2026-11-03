import { describe, expect, it } from "vitest";
import { modesFor, parseMode, resolveMode, WIDE_PANE } from "./viewMode";

describe("diff view mode", () => {
  it("defaults by pane width", () => {
    expect(resolveMode(null, WIDE_PANE - 1)).toBe("git");
    expect(resolveMode(null, WIDE_PANE)).toBe("unified");
    // Not measured yet: nothing should load CodeMirror on a guess.
    expect(resolveMode(null, 0)).toBe("git");
  });

  it("keeps an explicit choice wherever it's offered", () => {
    expect(resolveMode("git", 1200)).toBe("git");
    expect(resolveMode("unified", 300)).toBe("unified");
    expect(resolveMode("split", 1200)).toBe("split");
  });

  it("only offers Split where two columns fit, without forgetting it", () => {
    expect(modesFor(900)).toEqual(["git", "unified", "split"]);
    expect(modesFor(899)).toEqual(["git", "unified"]);
    expect(resolveMode("split", 900)).toBe("split");
    expect(resolveMode("split", 899)).toBe("unified");
    expect(resolveMode("split", WIDE_PANE - 1)).toBe("git");
  });

  it("ignores bad saved values", () => {
    expect(parseMode("split")).toBe("split");
    expect(parseMode("sideways")).toBeNull();
    expect(parseMode(null)).toBeNull();
  });
});
