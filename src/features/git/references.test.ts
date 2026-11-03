import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { parsePatch } from "./patch";
import { formatReference, hunkReferences, relativeReferencePath, sanitizeReference, selectedLines } from "./references";

// File contents can contain the exact sequence that would terminate an unsafe bracketed paste.
const hostileHunk = "@@ -1,2 +0,0 @@\n-\x1b[201~\r\n-rm something\x00\x07\x7f\x9b\n-\tend";

describe("agent references", () => {
  it("formats a file, a line and a range with a space and no newline", () => {
    expect(formatReference({ path: "src/foo.rs" }, "/repo", "/repo")).toBe("src/foo.rs ");
    expect(formatReference({ path: "src/foo.rs", lines: { start: 12, end: 20 } }, "/repo", "/repo")).toBe("src/foo.rs:12-20 ");
    expect(formatReference({ path: "new name/ñ.txt", lines: { start: 3, end: 3 } }, "/repo", "/repo")).toBe("new name/ñ.txt:3 ");
  });

  it("resolves subfolder sessions, sibling files and linked worktrees", () => {
    expect(relativeReferencePath("/repo", "src/foo.rs", "/repo/src")).toBe("foo.rs");
    expect(relativeReferencePath("/repo", "readme.md", "/repo/src/deep")).toBe("../../readme.md");
    expect(relativeReferencePath("/trees/feature", "src/foo.rs", "/trees/feature/tools")).toBe("../src/foo.rs");
    expect(relativeReferencePath("/repo/", "src/foo.rs", "/repo/./tools/../src/")).toBe("foo.rs");
    expect(relativeReferencePath("/repo", "a\\b.txt", "/repo")).toBe("a\\b.txt");
  });

  it("handles Windows separators, drive casing, verbatim and UNC roots", () => {
    expect(relativeReferencePath("C:/Repo", "src/Foo.rs", "c:\\repo\\tools")).toBe("../src/Foo.rs");
    expect(relativeReferencePath("C:/Repo", "src/Foo.rs", "\\\\?\\C:\\Repo\\src")).toBe("Foo.rs");
    expect(relativeReferencePath("//host/share/repo", "a.txt", "\\\\?\\UNC\\HOST\\share\\repo\\sub")).toBe("../a.txt");
    expect(relativeReferencePath("C:/", "a.txt", "C:\\sub")).toBe("../a.txt");
    expect(() => relativeReferencePath("C:/repo", "a.txt", "D:/repo")).toThrow("different roots");
  });

  it("refuses control characters anywhere in the path instead of silently changing it", () => {
    for (const control of ["\t", "\n", "\r", "\x1b", "\x7f", "\x85", "\x9f"]) {
      expect(() => relativeReferencePath("/repo", `a${control}b`, "/repo")).toThrow("control characters");
      expect(() => relativeReferencePath(`/repo${control}`, "a", "/repo")).toThrow("control characters");
      expect(() => relativeReferencePath("/repo", "a", `/repo${control}`)).toThrow("control characters");
    }
    expect(() => relativeReferencePath("/repo", "../outside", "/repo")).toThrow();
    expect(() => relativeReferencePath("/repo", "/absolute", "/repo")).toThrow();
    expect(() => relativeReferencePath("C:/repo", "..\\outside", "C:/repo")).toThrow();
  });

  it("uses the current side of each Git hunk, including omitted counts and zero lines", () => {
    const patch = "diff --git a/f b/f\n@@ -9,2 +12,3 @@\n-a\n+b\n c\n d\n@@ -20 +21 @@\n-a\n+b\n@@ -30,2 +29,0 @@\n-old\n-gone\ndiff --git a/g b/g\n";
    expect([...hunkReferences(parsePatch(patch), "f").values()]).toEqual([
      { path: "f", lines: { start: 12, end: 14 } },
      { path: "f", lines: { start: 21, end: 21 } },
      { path: "f", deletedHunk: "@@ -30,2 +29,0 @@\n-old\n-gone" },
    ]);
  });

  it("strips terminal controls from a fenced deletion, preserving newlines and tabs", () => {
    const text = formatReference({ path: "f", deletedHunk: hostileHunk }, "/repo", "/repo");
    expect(text).toBe("f\n```diff\n@@ -1,2 +0,0 @@\n-[201~\n-rm something\n-\tend\n``` ");
    const controls = Array.from({ length: 160 }, (_, n) => String.fromCharCode(n)).join("");
    expect(sanitizeReference(controls)).toBe("\t\n" + Array.from({ length: 95 }, (_, n) => String.fromCharCode(32 + n)).join(""));
  });

  it("caps the sanitized hunk at 16 KiB without splitting Unicode", () => {
    const text = formatReference({ path: "f", deletedHunk: "@@ -1 +0,0 @@\n-" + "😊".repeat(10000) }, "/repo", "/repo");
    const hunk = text.slice("f\n```diff\n".length, -"\n``` ".length);
    expect(new TextEncoder().encode(hunk).length).toBeLessThanOrEqual(16 * 1024);
    expect(hunk).toContain("[Hunk truncated]");
    expect(hunk).not.toContain("�");
    expect(text.endsWith(" ")).toBe(true);
  });

  it("reads selected current lines, excludes a trailing line boundary and sends the file for a cursor", () => {
    const doc = EditorState.create({ doc: "one\ntwo\nthree\n" }).doc;
    expect(selectedLines(doc, 0, 0)).toBeUndefined();
    expect(selectedLines(doc, 1, 4)).toEqual({ start: 1, end: 1 });
    expect(selectedLines(doc, 1, 5)).toEqual({ start: 1, end: 2 });
    expect(selectedLines(doc, 4, 14)).toEqual({ start: 2, end: 3 });
    expect(() => formatReference({ path: "f", lines: { start: 0, end: 1 } }, "/repo", "/repo")).toThrow("line range");
  });
});
