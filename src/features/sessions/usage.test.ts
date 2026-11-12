import { describe, expect, it } from "vitest";
import { level, percent, tokens } from "./usage";

describe("usage formatting", () => {
  it("shortens token counts", () => {
    expect(tokens(950)).toBe("950");
    expect(tokens(15_500)).toBe("15.5k");
    expect(tokens(15_000)).toBe("15k");
    expect(tokens(200_000)).toBe("200k");
    expect(tokens(1_000_000)).toBe("1M");
    expect(tokens(1_250_000)).toBe("1.3M");
  });

  it("rounds percentages", () => {
    expect(percent(23.5)).toBe("24%");
    expect(percent(8)).toBe("8%");
  });

  it("flags usage near a limit", () => {
    expect(level(null)).toBe("ok");
    expect(level(79.9)).toBe("ok");
    expect(level(80)).toBe("warn");
    expect(level(95)).toBe("critical");
  });
});
