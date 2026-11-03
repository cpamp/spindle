import { Chunk } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import type { Hunk } from "../../services/git";
import { changesFromHunks } from "./hunks";

const hunk = (baseStart: number, baseLines: number, currentStart: number, currentLines: number): Hunk => ({ baseStart, baseLines, currentStart, currentLines });
const doc = (text: string) => Text.of(text.split("\n"));

/** What the merge view would draw: for each chunk, the text on each side. */
function chunks(a: string, b: string, hunks: Hunk[], now?: () => number) {
  const [docA, docB] = [doc(a), doc(b)];
  return Chunk.build(docA, docB, { override: changesFromHunks(hunks, now) }).map((chunk) => [
    docA.sliceString(chunk.fromA, Math.min(chunk.toA, docA.length)),
    docB.sliceString(chunk.fromB, Math.min(chunk.toB, docB.length)),
  ]);
}

describe("changes from Git's hunks", () => {
  // These hunks are `git diff -U0` output for these texts, as in `fixtures/hunks.txt`.
  it("marks replaced lines", () => {
    expect(chunks("one\ntwo\nthree\n", "one\nTWO\nthree\n", [hunk(2, 1, 2, 1)])).toEqual([["two\n", "TWO\n"]]);
  });

  it("marks additions at the start, in the middle and at the end", () => {
    expect(chunks("a\nb\n", "new\na\nb\n", [hunk(0, 0, 1, 1)])).toEqual([["", "new\n"]]);
    expect(chunks("a\nb\n", "a\nnew\nb\n", [hunk(1, 0, 2, 1)])).toEqual([["", "new\n"]]);
    expect(chunks("a\nb\n", "a\nb\nnew\n", [hunk(2, 0, 3, 1)])).toEqual([["", "new\n"]]);
  });

  it("marks deletions at the start, in the middle and at the end", () => {
    expect(chunks("old\na\nb\n", "a\nb\n", [hunk(1, 1, 0, 0)])).toEqual([["old\n", ""]]);
    expect(chunks("a\nold\nb\n", "a\nb\n", [hunk(2, 1, 1, 0)])).toEqual([["old\n", ""]]);
    expect(chunks("a\nb\nold\n", "a\nb\n", [hunk(3, 1, 2, 0)])).toEqual([["old\n", ""]]);
  });

  it("handles a last line with no newline", () => {
    expect(chunks("a\nb", "a\nb\n", [hunk(2, 1, 2, 1)])).toEqual([["b", "b\n"]]);
    expect(chunks("a\nb", "a\nB", [hunk(2, 1, 2, 1)])).toEqual([["b", "B"]]);
    expect(chunks("a\n", "a\nb", [hunk(1, 0, 2, 1)])).toEqual([["", "b"]]);
  });

  it("keeps separate hunks separate, whatever the diff would prefer", () => {
    const a = "a\nsame\nb\nsame\nc\n";
    expect(chunks(a, "A\nsame\nb\nsame\nC\n", [hunk(1, 1, 1, 1), hunk(5, 1, 5, 1)])).toEqual([["a\n", "A\n"], ["c\n", "C\n"]]);
  });

  it("takes everything as the change when a side is empty", () => {
    expect(changesFromHunks([])("", "new\nfile\n")).toEqual([{ fromA: 0, toA: 0, fromB: 0, toB: 9 }]);
    expect(changesFromHunks([])("old\n", "")).toEqual([{ fromA: 0, toA: 4, fromB: 0, toB: 0 }]);
    expect(changesFromHunks([])("", "")).toEqual([]);
  });

  it("marks only the changed words in a small hunk", () => {
    const [a, b] = ["a\nfn line_5() {}\nb\n", "a\nfn line_five() {}\nb\n"];
    const changes = changesFromHunks([hunk(2, 1, 2, 1)])(a, b);
    expect(changes.map((change) => [a.slice(change.fromA, change.toA), b.slice(change.fromB, change.toB)])).toEqual([["5", "five"]]);
  });

  it("still marks a line when only its line ending changed", () => {
    // Both sides arrive with every line break as `\n`, so these lines look the same here.
    expect(changesFromHunks([hunk(1, 1, 1, 1)])("a\nb\n", "a\nb\n")).toEqual([{ fromA: 0, toA: 2, fromB: 0, toB: 2 }]);
  });

  it("marks whole lines past the limits on word marking", () => {
    const long = "x".repeat(3000);
    expect(changesFromHunks([hunk(1, 1, 1, 1)])(`${long}\n`, `${long}y\n`)).toEqual([{ fromA: 0, toA: 3001, fromB: 0, toB: 3002 }]);

    const a = "aa\nbb\ncc\n";
    const b = "aX\nbX\ncX\n";
    const hunks = [hunk(1, 1, 1, 1), hunk(2, 1, 2, 1), hunk(3, 1, 3, 1)];
    let time = 0;
    const changes = changesFromHunks(hunks, () => (time += 60))(a, b);
    // The deadline is 100 ms after the start, and each check moves the clock on by 60 ms.
    expect(changes).toEqual([
      { fromA: 1, toA: 2, fromB: 1, toB: 2 },
      { fromA: 3, toA: 6, fromB: 3, toB: 6 },
      { fromA: 6, toA: 9, fromB: 6, toB: 9 },
    ]);
  });

  it("refuses lines that aren't in the file", () => {
    const changes = (start: number, lines: number) => changesFromHunks([hunk(start, lines, 1, 1)])("a\nb\n", "A\nb\n");
    expect(() => changes(9, 1)).toThrow("changed while");
    expect(() => changes(2, 5)).toThrow("changed while");
    expect(() => changes(0, 1)).toThrow("changed while");
    expect(() => changesFromHunks([hunk(1, 1, 9, 0)])("a\nb\n", "A\nb\n")).toThrow("changed while");
  });
});
