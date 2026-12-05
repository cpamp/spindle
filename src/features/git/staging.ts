// What the Changes lists show while Git catches up. A click changes the lists at once; Git's answer
// replaces them later. Each click has an epoch, and a read of Git started after the click's action
// finished already reflects it, so its overlay is dropped then.

import type { FileChange, WorkspaceChanges } from "../../services/git";

export type Op = "stage" | "unstage";

/**
 * A click shown before Git confirms it. `file` is the row clicked. `lines` moved only some of it,
 * so the file stays on the side it came from as well.
 */
export interface Overlay {
  op: Op;
  file: FileChange;
  lines: boolean;
  epoch: number;
}

export interface Lists {
  staged: FileChange[];
  unstaged: FileChange[];
}

const byPath = (a: FileChange, b: FileChange) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);

function put(list: FileChange[], file: FileChange): FileChange[] {
  return list.some((f) => f.path === file.path) ? list : [...list, file].sort(byPath);
}

const without = (list: FileChange[], path: string) => list.filter((f) => f.path !== path);

/** The staged entry an unstaged file becomes. */
export const toStaged = (file: FileChange): FileChange => ({ ...file, status: file.status === "?" ? "A" : file.status, originalPath: null });

/** The unstaged entries a staged file becomes: a rename splits into a deletion and a new file. */
export function toUnstaged(file: FileChange): FileChange[] {
  const fresh = { ...file, status: "?", originalPath: null, added: null, deleted: null };
  if (file.status === "A" || file.status === "C") return [fresh];
  if (file.status === "R" && file.originalPath) {
    return [fresh, { ...file, status: "D", path: file.originalPath, originalPath: null, added: null, deleted: null }];
  }
  return [{ ...file, originalPath: null }];
}

function applyOne(lists: Lists, overlay: Overlay): Lists {
  const { file } = overlay;
  if (overlay.op === "stage") {
    const staged = put(lists.staged, toStaged(file));
    return { staged, unstaged: overlay.lines ? lists.unstaged : without(lists.unstaged, file.path) };
  }
  const unstaged = toUnstaged(file).reduce(put, lists.unstaged);
  return { staged: overlay.lines ? lists.staged : without(lists.staged, file.path), unstaged };
}

/** Stage all leaves conflicts where they are, as the backend does. */
function applyAll(lists: Lists, op: Op): Lists {
  if (op === "stage") {
    const moving = lists.unstaged.filter((f) => f.status !== "U");
    return { staged: moving.map(toStaged).reduce(put, lists.staged), unstaged: lists.unstaged.filter((f) => f.status === "U") };
  }
  return { staged: [], unstaged: lists.staged.flatMap(toUnstaged).reduce(put, lists.unstaged) };
}

/** Git's lists with every click not yet in them applied over the top, oldest first. */
export function applyOverlays(snapshot: Lists, overlays: Iterable<Overlay>, all: { op: Op; epoch: number } | null): Lists {
  const steps: ({ all: Op; epoch: number } | Overlay)[] = [...overlays];
  if (all) steps.push({ all: all.op, epoch: all.epoch });
  steps.sort((a, b) => a.epoch - b.epoch);
  let lists: Lists = { staged: snapshot.staged, unstaged: snapshot.unstaged };
  for (const step of steps) lists = "all" in step ? applyAll(lists, step.all) : applyOne(lists, step);
  return lists;
}

/** Several clicks on files become one Git call each way: the last click on a path wins. */
export function netPaths(clicks: readonly { op: Op; paths: readonly string[] }[]): { stage: string[]; unstage: string[] } {
  const last = new Map<string, Op>();
  for (const click of clicks) for (const path of click.paths) last.set(path, click.op);
  const stage: string[] = [];
  const unstage: string[] = [];
  for (const [path, op] of last) (op === "stage" ? stage : unstage).push(path);
  return { stage, unstage };
}

export const listsOf = (changes: WorkspaceChanges): Lists => ({ staged: changes.staged, unstaged: changes.unstaged });
