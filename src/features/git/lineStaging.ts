// Staging and unstaging some of a file's lines. The new index copy is worked out here from the two
// sides already on screen and written whole (`setIndexText`), not applied as a patch, so context
// and whitespace settings can't make it fail. Line numbers are Git's, from 1.

import type { Hunk } from "../../services/git";

/** Picked lines: deletions by their line in the base side, additions by theirs in the current side. */
export interface LinePick {
  deleted: ReadonlySet<number>;
  added: ReadonlySet<number>;
}

/** Picked lines, with the hunks their numbers refer to. */
export interface Picked {
  pick: LinePick;
  hunks: Hunk[];
}

export interface LineRange {
  start: number;
  end: number;
}

/** Lines with their own line endings, so CRLF and a missing final newline survive. */
export function splitLines(text: string): string[] {
  const lines: string[] = [];
  let start = 0;
  for (let at = text.indexOf("\n"); at !== -1; at = text.indexOf("\n", at + 1)) {
    lines.push(text.slice(start, at + 1));
    start = at + 1;
  }
  if (start < text.length) lines.push(text.slice(start));
  return lines;
}

/** Git gives no hunks when one side is empty: all of the other side is the change. */
export function effectiveHunks(base: string, current: string, hunks: readonly Hunk[]): Hunk[] {
  if (hunks.length || (base && current)) return [...hunks];
  const baseLines = splitLines(base).length;
  const currentLines = splitLines(current).length;
  if (!baseLines && !currentLines) return [];
  return [{ baseStart: baseLines ? 1 : 0, baseLines, currentStart: currentLines ? 1 : 0, currentLines }];
}

/**
 * The base side with some of the changes made: a deleted line goes when `takeDeleted` says so, an
 * added line comes when `takeAdded` does. Kept deletions come before additions, as Git orders them.
 */
export function combine(base: string, current: string, hunks: readonly Hunk[], takeDeleted: (line: number) => boolean, takeAdded: (line: number) => boolean): string {
  const before = splitLines(base);
  const after = splitLines(current);
  const out: string[] = [];
  const push = (line: string | undefined) => {
    if (line === undefined) throw new Error("the file changed while it was being read");
    // A line that had no newline because it was last isn't last any more.
    const previous = out[out.length - 1];
    if (previous !== undefined && !previous.endsWith("\n")) out[out.length - 1] = previous + (line.endsWith("\r\n") ? "\r\n" : "\n");
    out.push(line);
  };
  let next = 1;
  for (const hunk of [...hunks].sort((a, b) => a.baseStart - b.baseStart)) {
    const first = hunk.baseLines ? hunk.baseStart : hunk.baseStart + 1;
    while (next < first) push(before[next++ - 1]);
    for (let i = 0; i < hunk.baseLines; i++, next++) if (!takeDeleted(next)) push(before[next - 1]);
    for (let i = 0; i < hunk.currentLines; i++) if (takeAdded(hunk.currentStart + i)) push(after[hunk.currentStart + i - 1]);
  }
  while (next <= before.length) push(before[next++ - 1]);
  return out.join("");
}

/** Staging: the index copy (base) with the picked changes from the disk copy (current). */
export const stagedText = (base: string, current: string, hunks: readonly Hunk[], pick: LinePick): string =>
  combine(base, current, hunks, (line) => pick.deleted.has(line), (line) => pick.added.has(line));

/** Unstaging: the index copy (current) with the picked changes put back as HEAD (base) had them. */
export const unstagedText = (base: string, current: string, hunks: readonly Hunk[], pick: LinePick): string =>
  combine(base, current, hunks, (line) => !pick.deleted.has(line), (line) => !pick.added.has(line));

function* range(start: number, count: number) {
  for (let i = 0; i < count; i++) yield start + i;
}

export const hunkPick = (hunk: Hunk): LinePick => ({
  deleted: new Set(range(hunk.baseStart, hunk.baseLines)),
  added: new Set(range(hunk.currentStart, hunk.currentLines)),
});

/** Every changed line is picked, so the whole file can be staged the ordinary way instead. */
export const coversAll = (hunks: readonly Hunk[], pick: LinePick): boolean =>
  hunks.every((h) => [...range(h.baseStart, h.baseLines)].every((l) => pick.deleted.has(l)) && [...range(h.currentStart, h.currentLines)].every((l) => pick.added.has(l)));

/**
 * The changes inside a selection. In the current side ("b"), selected added lines are picked, and
 * so are the deletions of every hunk the selection touches: in the unified view they can't be
 * selected on their own. In the base side ("a", split view only), just the selected deletions.
 */
export function selectionPick(hunks: readonly Hunk[], selected: LineRange, side: "a" | "b"): LinePick | null {
  const deleted = new Set<number>();
  const added = new Set<number>();
  for (const hunk of hunks) {
    if (side === "a") {
      for (const line of range(hunk.baseStart, hunk.baseLines)) if (line >= selected.start && line <= selected.end) deleted.add(line);
      continue;
    }
    const touched = hunk.currentLines
      ? hunk.currentStart <= selected.end && hunk.currentStart + hunk.currentLines - 1 >= selected.start
      : hunk.currentStart >= selected.start - 1 && hunk.currentStart <= selected.end;
    if (!touched) continue;
    for (const line of range(hunk.baseStart, hunk.baseLines)) deleted.add(line);
    for (const line of range(hunk.currentStart, hunk.currentLines)) if (line >= selected.start && line <= selected.end) added.add(line);
  }
  return deleted.size || added.size ? { deleted, added } : null;
}

/** The current-side line a hunk's button goes beside: a deletion has none, so the line after it. */
export function anchorLine(hunk: Hunk, lines: number): number {
  const line = hunk.currentLines ? hunk.currentStart : hunk.currentStart + 1;
  return Math.max(1, Math.min(line, lines));
}

interface ChunkLike {
  fromA: number;
  toA: number;
  fromB: number;
  toB: number;
}
interface DocLike {
  length: number;
  lineAt: (position: number) => { number: number };
}

/**
 * CodeMirror's own diff, for a file with unsaved edits, as hunks. A chunk's `to` is one past the
 * newline of its last line, and may be one past the end of the document.
 */
export function hunksFromChunks(chunks: readonly ChunkLike[], a: DocLike, b: DocLike): Hunk[] {
  const lines = (doc: DocLike, from: number, to: number): [number, number] => {
    if (from === to) return [doc.lineAt(from).number - 1, 0];
    const start = doc.lineAt(from).number;
    return [start, doc.lineAt(Math.min(to - 1, doc.length)).number - start + 1];
  };
  return chunks.map((chunk) => {
    const [baseStart, baseLines] = lines(a, chunk.fromA, chunk.toA);
    const [currentStart, currentLines] = lines(b, chunk.fromB, chunk.toB);
    return { baseStart, baseLines, currentStart, currentLines };
  });
}

/** CRLF when every line break is one; mixed endings are left alone (not editable). */
export function lineEnding(text: string): "\n" | "\r\n" | "mixed" {
  const breaks = (text.match(/\n/g) ?? []).length;
  const crlf = (text.match(/\r\n/g) ?? []).length;
  if (crlf === 0) return "\n";
  return crlf === breaks ? "\r\n" : "mixed";
}

/** An editor's text, which always uses `\n`, in the file's own line endings. */
export const withEnding = (text: string, ending: "\n" | "\r\n"): string => (ending === "\n" ? text : text.replace(/\n/g, "\r\n"));
