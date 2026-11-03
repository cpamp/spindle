// References are ordinary text, independent of any provider's mention syntax.
import type { PatchLine } from "./patch";

export interface LineRange { start: number; end: number }
export interface ChangeReference {
  path: string;
  lines?: LineRange;
  /** A hunk with no lines in the current file. */
  deletedHunk?: string;
}

/** C0 except LF and TAB, DEL and C1. In particular, remove bracketed-paste escape bytes. */
export function sanitizeReference(text: string): string {
  return Array.from(text).filter((c) => {
    const n = c.codePointAt(0)!;
    return n === 9 || n === 10 || (n >= 32 && (n < 127 || n > 159));
  }).join("");
}

function checkPath(path: string): void {
  if (!path || Array.from(path).some((c) => c.charCodeAt(0) < 32 || (c.charCodeAt(0) >= 127 && c.charCodeAt(0) <= 159))) {
    throw new Error("Can't send a path containing control characters.");
  }
}

function absolutePath(path: string): { root: string; parts: string[]; windows: boolean } {
  checkPath(path);
  // Git and session paths can use either Windows separators or verbatim prefixes.
  let value = path.replace(/^\\\\\?\\UNC\\/i, "//").replace(/^\\\\\?\\/, "");
  const windows = /^[a-z]:[\\/]/i.test(value) || /^[\\/]{2}[^\\/]/.test(value);
  if (windows) value = value.replaceAll("\\", "/");
  const match = windows ? /^(?:[a-z]:|\/\/[^/]+\/[^/]+)(?:\/|$)/i.exec(value) : /^\//.exec(value);
  if (!match) throw new Error("Can't resolve the agent's working folder.");
  const root = match[0].replace(/\/$/, "");
  const parts: string[] = [];
  for (const part of value.slice(match[0].length).split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") parts.pop();
    else parts.push(part);
  }
  return { root, parts, windows };
}

/** Relative to the session's actual startup folder, not the saved workspace configuration. */
export function relativeReferencePath(repoRoot: string, path: string, cwd: string): string {
  checkPath(path);
  const repo = absolutePath(repoRoot);
  const agent = absolutePath(cwd);
  if (path.startsWith("/") || path.split("/").some((p) => p === "..") || (repo.windows && /[\\:]/.test(path))) {
    throw new Error("Can't send an invalid repository-relative path.");
  }
  const equal = (a: string, b: string) => repo.windows ? a.toLowerCase() === b.toLowerCase() : a === b;
  if (repo.windows !== agent.windows || !equal(repo.root, agent.root)) {
    throw new Error("The file and the agent's working folder are on different roots.");
  }
  const target = [...repo.parts, ...path.split("/").filter((p) => p && p !== ".")];
  let common = 0;
  while (common < target.length && common < agent.parts.length && equal(target[common]!, agent.parts[common]!)) common++;
  return [...agent.parts.slice(common).map(() => ".."), ...target.slice(common)].join("/") || ".";
}

/** Keep valid Unicode within the byte budget, including the truncation notice. */
function cappedHunk(text: string): string {
  const limit = 16 * 1024;
  const bytes = new TextEncoder().encode(text);
  if (bytes.length <= limit) return text;
  const suffix = "\n[Hunk truncated]";
  let end = limit - new TextEncoder().encode(suffix).length;
  while ((bytes[end]! & 0xc0) === 0x80) end--;
  return new TextDecoder().decode(bytes.subarray(0, end)) + suffix;
}

export function formatReference(reference: ChangeReference, repoRoot: string, cwd: string): string {
  const path = relativeReferencePath(repoRoot, reference.path, cwd);
  if (reference.deletedHunk !== undefined) {
    const hunk = cappedHunk(sanitizeReference(reference.deletedHunk));
    return `${path}\n\`\`\`diff\n${hunk}\n\`\`\` `;
  }
  const range = reference.lines;
  if (range && (!Number.isSafeInteger(range.start) || !Number.isSafeInteger(range.end) || range.start < 1 || range.end < range.start)) {
    throw new Error("Can't send an invalid line range.");
  }
  return `${path}${range ? `:${range.start}${range.end === range.start ? "" : `-${range.end}`}` : ""} `;
}

/** Indexed by hunk header, so the view can put a Send button beside each real @@ line. */
export function hunkReferences(lines: PatchLine[], path: string): Map<number, ChangeReference> {
  const result = new Map<number, ChangeReference>();
  for (let i = 0; i < lines.length; i++) {
    if (lines[i]!.kind !== "hunk") continue;
    const match = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@/.exec(lines[i]!.text);
    if (!match) continue;
    const start = Number(match[1]);
    const count = match[2] === undefined ? 1 : Number(match[2]);
    if (count > 0) result.set(i, { path, lines: { start, end: start + count - 1 } });
    else {
      let end = i + 1;
      while (end < lines.length && lines[end]!.kind !== "hunk" && lines[end]!.kind !== "header") end++;
      result.set(i, { path, deletedHunk: lines.slice(i, end).map((line) => line.text).join("\n") });
    }
  }
  return result;
}

/** A selection ending at the next line's start excludes that next line. Empty means whole file. */
export function selectedLines(doc: { lineAt: (position: number) => { number: number } }, from: number, to: number): LineRange | undefined {
  return from === to ? undefined : { start: doc.lineAt(from).number, end: doc.lineAt(to - 1).number };
}
