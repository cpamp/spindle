import { describe, expect, it } from "vitest";
import { randomAgentName } from "./names";

const sequence = (...values: number[]) => {
  let i = 0;
  return () => values[i++ % values.length]!;
};

describe("randomAgentName", () => {
  it("joins an adjective and a noun", () => {
    expect(randomAgentName([], sequence(0, 0))).toBe("amber-badger");
    expect(randomAgentName([], sequence(0.999, 0.999))).toBe("witty-willow");
    expect(randomAgentName([])).toMatch(/^[a-z]+-[a-z]+$/);
  });

  it("skips names already in use", () => {
    expect(randomAgentName(["amber-badger"], sequence(0, 0, 0.999, 0.999))).toBe("witty-willow");
  });

  it("still returns a name when every attempt is taken", () => {
    expect(randomAgentName(["amber-badger"], sequence(0))).toBe("amber-badger");
  });
});
