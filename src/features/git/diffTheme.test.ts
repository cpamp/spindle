import { describe, expect, it } from "vitest";
import { terminalTheme } from "../../terminal/theme";
import { syntaxVariables } from "./diffTheme";

describe("diff theme", () => {
  it("takes syntax colours from the terminal palette of each theme", () => {
    const dark = syntaxVariables(terminalTheme("dark"));
    const light = syntaxVariables(terminalTheme("light"));
    expect(dark).toContain(`--syntax-keyword: ${terminalTheme("dark").magenta}`);
    expect(light).toContain(`--syntax-keyword: ${terminalTheme("light").magenta}`);
    expect(dark).not.toBe(light);
    for (const style of [dark, light]) expect(style).not.toContain("undefined");
  });
});
