import { expect, it } from "vitest";
import { formatEnv, parseEnv } from "./env";
it("preserves values, equals signs and empty overrides", () => {
  expect(parseEnv(" A = a=b \r\nEMPTY=\n\n")).toEqual({ A: " a=b ", EMPTY: "" });
});
it("handles special object property names as ordinary environment names", () => {
  expect(Object.entries(parseEnv("__proto__=value"))).toEqual([["__proto__", "value"]]);
});
it("rejects malformed environment overrides", () => {
  for (const text of ["missing", "=value", "  =value", "A=\0"]) expect(() => parseEnv(text)).toThrow();
});
it("formats overrides so they parse back unchanged", () => {
  const env = { A: " a=b ", EMPTY: "", PATH: "C:\\x;C:\\y" };
  expect(parseEnv(formatEnv(env))).toEqual(env);
  expect(formatEnv({})).toBe("");
});
