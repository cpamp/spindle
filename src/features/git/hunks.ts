// Git's changes, in the form CodeMirror's merge view takes. Its own diff is far too slow to run on
// the UI thread for big changes (D48), and it would disagree with Git's counts. Marking the changed
// words inside a hunk still uses it, because a hunk is small.

import { Change, diff } from "@codemirror/merge";
import type { Hunk } from "../../services/git";

/** Its cost grows with the square of the text: about 90 ms for a hunk with this much on each side. */
const WORD_MARKING_HUNK_LIMIT = 2048;
/** After this, the remaining hunks are marked as whole lines. */
const WORD_MARKING_MS = 100;

function lineStarts(text: string): number[] {
  const starts = [0];
  for (let at = text.indexOf("\n"); at !== -1; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
  return starts;
}

/** Offsets of whole lines, with their line breaks. With no lines, the point after line `start`. */
function lineRange(starts: number[], length: number, start: number, lines: number): [number, number] {
  const last = start + lines - 1;
  if (start < 0 || last > starts.length || (lines > 0 && start < 1)) {
    throw new Error("the file changed while it was being read");
  }
  const after = (line: number) => starts[line] ?? length;
  return lines ? [after(start - 1), after(last)] : [after(start), after(start)];
}

/** For `diffConfig.override`, which gets both sides with every line break as `\n`. */
export function changesFromHunks(hunks: readonly Hunk[], now: () => number = () => performance.now()) {
  return (a: string, b: string): readonly Change[] => {
    if (!a || !b) return a || b ? [new Change(0, a.length, 0, b.length)] : [];
    const startsA = lineStarts(a);
    const startsB = lineStarts(b);
    const deadline = now() + WORD_MARKING_MS;
    const changes: Change[] = [];
    for (const hunk of hunks) {
      const [fromA, toA] = lineRange(startsA, a.length, hunk.baseStart, hunk.baseLines);
      const [fromB, toB] = lineRange(startsB, b.length, hunk.currentStart, hunk.currentLines);
      const markWords = toA > fromA && toB > fromB && toA - fromA <= WORD_MARKING_HUNK_LIMIT && toB - fromB <= WORD_MARKING_HUNK_LIMIT && now() < deadline;
      const words = markWords ? diff(a.slice(fromA, toA), b.slice(fromB, toB)) : [];
      // No words differ when only a line ending changed. Git still counts the line, so it's marked.
      if (words.length === 0) changes.push(new Change(fromA, toA, fromB, toB));
      for (const word of words) changes.push(new Change(fromA + word.fromA, fromA + word.toA, fromB + word.fromB, fromB + word.toB));
    }
    return changes;
  };
}
