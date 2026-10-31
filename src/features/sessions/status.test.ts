import { describe, expect, it } from "vitest";
import { statusLabel } from "./status";

describe("statusLabel", () => {
  it("labels each state", () => {
    expect(statusLabel({ state: "running" })).toBe("running");
    expect(statusLabel({ state: "stopping" })).toBe("stopping…");
    expect(statusLabel({ state: "exited", code: 3, stopped: false })).toBe("exited (3)");
    expect(statusLabel({ state: "exited", code: 0xc000013a, stopped: false })).toBe("exited (0xC000013A)");
    expect(statusLabel({ state: "exited", code: 1, stopped: true })).toBe("stopped");
    expect(statusLabel({ state: "exited", code: null, stopped: false })).toBe("exited");
  });
});
