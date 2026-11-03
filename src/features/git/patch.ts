// Splits `git diff` output into classified lines. Pure, and only classifies: the view draws each
// line as a text node, so file contents can't inject markup.

export type PatchLineKind = "header" | "hunk" | "add" | "delete" | "context" | "note";

export interface PatchLine {
  kind: PatchLineKind;
  text: string;
}

/**
 * Headers until the first `@@`, then the first character decides, until the next `diff --git`. So
 * a deleted line reading `-- x` is a deletion, and only a real header counts as one.
 */
export function parsePatch(patch: string): PatchLine[] {
  const lines = patch.split("\n");
  if (lines.at(-1) === "") lines.pop();
  let inHunk = false;
  return lines.map((raw) => {
    const text = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
    if (text.startsWith("diff --git ")) inHunk = false;
    if (text.startsWith("@@")) {
      inHunk = true;
      return { kind: "hunk", text };
    }
    return { kind: inHunk ? hunkLine(text) : "header", text };
  });
}

function hunkLine(text: string): PatchLineKind {
  switch (text[0]) {
    case "+":
      return "add";
    case "-":
      return "delete";
    case "\\":
      return "note";
    default:
      return "context";
  }
}
