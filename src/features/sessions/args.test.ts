import { describe, expect, it } from "vitest";
import { joinArgs, splitArgs } from "./args";

describe("splitArgs", () => {
  it("splits on whitespace", () => {
    expect(splitArgs("  -a  b\tc ")).toEqual(["-a", "b", "c"]);
  });

  it("groups quoted text and keeps the other quote kind literally", () => {
    expect(splitArgs(`-Command "Get-Date; echo 'hi'" 'a "b"'`)).toEqual([
      "-Command",
      "Get-Date; echo 'hi'",
      'a "b"',
    ]);
  });

  it("joins adjacent quoted and plain parts and keeps empty quotes", () => {
    expect(splitArgs(`--dir="C:\\Program Files" ""`)).toEqual(["--dir=C:\\Program Files", ""]);
  });

  it("rejects unclosed quotes", () => {
    expect(() => splitArgs(`"open`)).toThrow(/Unclosed/);
  });

  it("returns nothing for empty input", () => {
    expect(splitArgs("   ")).toEqual([]);
  });
});

describe("joinArgs", () => {
  it("round-trips through splitArgs", () => {
    const cases = [
      [],
      ["--model", "two words", ""],
      ["C:\\Program Files\\x", `say "hi"`, "it's", `both ' and "`, "\ttab"],
    ];
    for (const args of cases) expect(splitArgs(joinArgs(args))).toEqual(args);
  });

  it("leaves plain arguments unquoted", () => {
    expect(joinArgs(["-a", "--x=1", "C:\\dir"])).toBe("-a --x=1 C:\\dir");
  });
});
