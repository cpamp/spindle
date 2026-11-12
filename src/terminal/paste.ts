// Multi-line paste guard. Without bracketed paste every line break reaches the program as Enter,
// so a multi-line paste can run or submit each line separately (decisions D67).

const LINE_BREAK = /\r\n|\r|\n/;

/** True when pasting `text` as-is would send at least one Enter. */
export function needsPasteConfirmation(text: string, bracketedPasteMode: boolean): boolean {
  return !bracketedPasteMode && LINE_BREAK.test(text);
}

/** Lines the paste spans; a trailing line break doesn't start another line. */
export function pastedLineCount(text: string): number {
  const lines = text.split(LINE_BREAK);
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
  return lines.length;
}

/** The paste as one line: each line trimmed, blank lines dropped, joined with spaces. */
export function joinPastedLines(text: string): string {
  return text
    .split(LINE_BREAK)
    .map((line) => line.trim())
    .filter((line) => line !== "")
    .join(" ");
}
