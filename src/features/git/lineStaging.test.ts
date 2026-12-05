import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import type { Hunk } from "../../services/git";
import { anchorLine, combine, coversAll, effectiveHunks, hunkPick, hunksFromChunks, lineEnding, selectionPick, splitLines, stagedText, unstagedText, withEnding } from "./lineStaging";

const hunk = (baseStart: number, baseLines: number, currentStart: number, currentLines: number): Hunk => ({ baseStart, baseLines, currentStart, currentLines });
const pick = (deleted: number[], added: number[]) => ({ deleted: new Set(deleted), added: new Set(added) });

// one two three four five → one TWO three five six: a replacement, a deletion and an addition.
const base = "one\ntwo\nthree\nfour\nfive\n";
const current = "one\nTWO\nthree\nfive\nsix\n";
const hunks = [hunk(2, 1, 2, 1), hunk(4, 1, 3, 0), hunk(5, 0, 5, 1)];

describe("splitLines", () => {
  it("keeps each line's ending, and a last line without one", () => {
    expect(splitLines("a\r\nb\nc")).toEqual(["a\r\n", "b\n", "c"]);
    expect(splitLines("")).toEqual([]);
    expect(splitLines("a\n")).toEqual(["a\n"]);
  });
});

describe("combine", () => {
  it("takes nothing, everything, or single hunks", () => {
    expect(stagedText(base, current, hunks, pick([], []))).toBe(base);
    expect(stagedText(base, current, hunks, pick([2, 4], [2, 5]))).toBe(current);
    expect(stagedText(base, current, hunks, hunkPick(hunks[0]!))).toBe("one\nTWO\nthree\nfour\nfive\n");
    expect(stagedText(base, current, hunks, hunkPick(hunks[1]!))).toBe("one\ntwo\nthree\nfive\n");
    expect(stagedText(base, current, hunks, hunkPick(hunks[2]!))).toBe("one\ntwo\nthree\nfour\nfive\nsix\n");
  });

  it("keeps a deleted line before an added one when only the addition is taken", () => {
    expect(stagedText(base, current, hunks, pick([], [2]))).toBe("one\ntwo\nTWO\nthree\nfour\nfive\n");
  });

  it("unstages by putting picked changes back", () => {
    // Staged side: HEAD is `base`, the index is `current`. Unstaging the first hunk only.
    expect(unstagedText(base, current, hunks, hunkPick(hunks[0]!))).toBe("one\ntwo\nthree\nfive\nsix\n");
    expect(unstagedText(base, current, hunks, pick([2, 4], [2, 5]))).toBe(base);
  });

  it("keeps CRLF, and gives a line that had no newline one when another follows it", () => {
    expect(stagedText("a\r\nb\r\n", "a\r\nB\r\nc\r\n", [hunk(2, 1, 2, 2)], pick([], [3]))).toBe("a\r\nb\r\nc\r\n");
    expect(stagedText("a\nb", "a\nb\nc\n", [hunk(2, 1, 2, 2)], pick([], [3]))).toBe("a\nb\nc\n");
  });

  it("refuses hunks that don't fit the text", () => {
    expect(() => combine("a\n", "b\n", [hunk(3, 1, 1, 1)], () => false, () => true)).toThrow();
  });
});

describe("effectiveHunks", () => {
  it("makes one hunk of a whole new or whole deleted file", () => {
    expect(effectiveHunks("", "a\nb\n", [])).toEqual([hunk(0, 0, 1, 2)]);
    expect(effectiveHunks("a\n", "", [])).toEqual([hunk(1, 1, 0, 0)]);
    expect(effectiveHunks("", "", [])).toEqual([]);
    expect(effectiveHunks("a\n", "b\n", [hunk(1, 1, 1, 1)])).toEqual([hunk(1, 1, 1, 1)]);
  });

  it("lets some lines of a new file be staged", () => {
    const whole = effectiveHunks("", "a\nb\nc\n", []);
    expect(stagedText("", "a\nb\nc\n", whole, pick([], [1, 3]))).toBe("a\nc\n");
  });
});

describe("selectionPick", () => {
  it("in the current side, picks selected additions and the deletions of hunks it touches", () => {
    expect(selectionPick(hunks, { start: 2, end: 2 }, "b")).toEqual(pick([2], [2]));
    // Line 3 is unchanged, but a deletion follows it.
    expect(selectionPick(hunks, { start: 3, end: 3 }, "b")).toEqual(pick([4], []));
    expect(selectionPick(hunks, { start: 1, end: 1 }, "b")).toBeNull();
    expect(selectionPick([hunk(2, 1, 2, 1)], { start: 4, end: 5 }, "b")).toBeNull();
  });

  it("in the base side, picks only the selected deletions", () => {
    expect(selectionPick(hunks, { start: 1, end: 4 }, "a")).toEqual(pick([2, 4], []));
    expect(selectionPick(hunks, { start: 3, end: 3 }, "a")).toBeNull();
  });
});

describe("coversAll", () => {
  it("says when a pick is the whole file", () => {
    expect(coversAll(hunks, pick([2, 4], [2, 5]))).toBe(true);
    expect(coversAll(hunks, pick([2], [2, 5]))).toBe(false);
  });
});

describe("anchorLine", () => {
  it("puts a deletion's button on the line after it, within the file", () => {
    expect(anchorLine(hunk(2, 1, 2, 1), 5)).toBe(2);
    expect(anchorLine(hunk(4, 1, 3, 0), 5)).toBe(4);
    expect(anchorLine(hunk(1, 1, 0, 0), 5)).toBe(1);
    expect(anchorLine(hunk(5, 1, 4, 0), 4)).toBe(4);
  });
});

describe("hunksFromChunks", () => {
  it("turns CodeMirror's chunks into Git-style hunks", () => {
    const a = Text.of(base.split("\n"));
    const b = Text.of(current.split("\n"));
    const at = (doc: Text, line: number) => doc.line(line).from;
    const chunks = [
      { fromA: at(a, 2), toA: at(a, 3), fromB: at(b, 2), toB: at(b, 3) },
      { fromA: at(a, 4), toA: at(a, 5), fromB: at(b, 4), toB: at(b, 4) },
      { fromA: a.length, toA: a.length, fromB: at(b, 5), toB: at(b, 6) },
    ];
    expect(hunksFromChunks(chunks, a, b)).toEqual(hunks);
    // With no final newline, `to` is one past the end of the document.
    const x = Text.of(["x", ""]);
    const y = Text.of(["x", "y"]);
    expect(hunksFromChunks([{ fromA: x.length, toA: x.length, fromB: 2, toB: y.length + 1 }], x, y)).toEqual([hunk(1, 0, 2, 1)]);
  });
});

describe("line endings", () => {
  it("finds CRLF, LF and mixed, and converts the editor's text back", () => {
    expect(lineEnding("a\r\nb\r\n")).toBe("\r\n");
    expect(lineEnding("a\nb")).toBe("\n");
    expect(lineEnding("a\r\nb\n")).toBe("mixed");
    expect(withEnding("a\nb\n", "\r\n")).toBe("a\r\nb\r\n");
    expect(withEnding("a\nb\n", "\n")).toBe("a\nb\n");
  });
});
