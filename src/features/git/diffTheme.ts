// CodeMirror's colours, from the app's. Everything is a CSS variable, so changing theme restyles an
// open view without rebuilding it. Diff colours match PatchView; syntax colours are the terminal's.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import type { ITheme } from "@xterm/xterm";

/** For the view's `style` attribute. The palette is in JS (`terminal/theme.ts`), not `app.css`. */
export function syntaxVariables(palette: ITheme): string {
  const variables = {
    keyword: palette.magenta,
    string: palette.green,
    number: palette.yellow,
    function: palette.blue,
    type: palette.cyan,
    tag: palette.red,
    comment: palette.brightBlack,
  };
  return Object.entries(variables)
    .map(([name, colour]) => `--syntax-${name}: ${colour}`)
    .join("; ");
}

export const diffHighlighting = syntaxHighlighting(
  HighlightStyle.define([
    { tag: [t.keyword, t.modifier, t.self], color: "var(--syntax-keyword)" },
    { tag: [t.string, t.special(t.string), t.regexp, t.character], color: "var(--syntax-string)" },
    { tag: [t.number, t.bool, t.null, t.atom, t.attributeName], color: "var(--syntax-number)" },
    { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName, t.heading], color: "var(--syntax-function)" },
    { tag: [t.typeName, t.className, t.namespace, t.link], color: "var(--syntax-type)" },
    { tag: [t.tagName, t.invalid], color: "var(--syntax-tag)" },
    { tag: [t.comment, t.meta], color: "var(--syntax-comment)" },
    { tag: t.heading, fontWeight: "bold" },
    { tag: t.strong, fontWeight: "bold" },
    { tag: t.emphasis, fontStyle: "italic" },
  ]),
);

const tint = (colour: string, percent: number) => `color-mix(in srgb, var(${colour}) ${percent}%, transparent)`;

export const diffTheme = EditorView.theme({
  "&": { height: "100%", fontSize: "12px", color: "var(--text)", backgroundColor: "var(--terminal-bg)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "inherit", lineHeight: "1.45" },
  ".cm-gutters": { color: "var(--muted)", backgroundColor: "var(--terminal-bg)", border: "0" },
  "&.cm-merge-a .cm-changedLine, .cm-deletedChunk": { backgroundColor: tint("--danger", 10) },
  "&.cm-merge-b .cm-changedLine": { backgroundColor: tint("--ok", 10) },
  "&.cm-merge-a .cm-changedText, .cm-deletedChunk .cm-deletedText": { background: tint("--danger", 28) },
  "&.cm-merge-b .cm-changedText": { background: tint("--ok", 28) },
  "&.cm-merge-a .cm-changedLineGutter, .cm-deletedLineGutter": { background: "var(--danger)" },
  "&.cm-merge-b .cm-changedLineGutter": { background: "var(--ok)" },
  ".cm-collapsedLines": { color: "var(--muted)", background: "var(--panel)" },
  // Its default marks are a character many monospace fonts draw as an empty box.
  ".cm-collapsedLines::before, .cm-collapsedLines::after": { content: "none" },
});
