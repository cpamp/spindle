import { describe, expect, it } from "vitest";
import { joinPastedLines, needsPasteConfirmation, pastedLineCount } from "./paste";

describe("multi-line paste guard", () => {
  it("asks only for text with a line break when bracketed paste is off", () => {
    expect(needsPasteConfirmation("one line", false)).toBe(false);
    expect(needsPasteConfirmation("a\nb", true)).toBe(false);
    for (const text of ["a\nb", "a\r\nb", "a\rb", "single line\n"]) {
      expect(needsPasteConfirmation(text, false)).toBe(true);
    }
  });

  it("counts lines without counting a trailing line break", () => {
    expect(pastedLineCount("a")).toBe(1);
    expect(pastedLineCount("a\n")).toBe(1);
    expect(pastedLineCount("a\r\nb\rc\n")).toBe(3);
    expect(pastedLineCount("a\n\nb")).toBe(3);
  });

  it("joins lines into one, trimming indentation and dropping blank lines", () => {
    expect(joinPastedLines("Error:\r\n\r\n   at Foo() +95\n   at Bar()\n")).toBe("Error: at Foo() +95 at Bar()");
    expect(joinPastedLines("one line")).toBe("one line");
  });
});
