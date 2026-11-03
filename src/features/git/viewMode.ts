// Which view of a file's changes a pane shows. It follows the pane's width, not the device's: a pane
// in a 2×2 grid can be as narrow as a phone. An explicit choice wins where it's offered.

export type DiffMode = "git" | "unified" | "split";

/** Also the width in ChangesPane's and PatchView's container queries. */
export const WIDE_PANE = 600;
/** With the file list beside it, each side gets about 310 px of code here. */
const SPLIT_PANE = 900;

const MODES: readonly DiffMode[] = ["git", "unified", "split"];

export const modesFor = (width: number): readonly DiffMode[] =>
  width >= SPLIT_PANE ? MODES : MODES.filter((mode) => mode !== "split");

/** A saved Split in a smaller pane gets that pane's default, and comes back when there's room. */
export function resolveMode(saved: DiffMode | null, width: number): DiffMode {
  if (saved && modesFor(width).includes(saved)) return saved;
  return width >= WIDE_PANE ? "unified" : "git";
}

export const parseMode = (raw: string | null): DiffMode | null =>
  MODES.find((mode) => mode === raw) ?? null;
