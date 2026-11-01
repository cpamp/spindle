import { describe, expect, it } from "vitest";
import type { SessionInfo, SessionStatus } from "../../services/sessions";
import { attentionLabel, dotState, statusLabel } from "./status";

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

describe("attentionLabel", () => {
  it("describes hook events plainly and fallbacks as possibilities", () => {
    const at = (reason: Parameters<typeof attentionLabel>[0]["reason"], message: string | null = null) =>
      attentionLabel({ reason, message, strength: reason === "bell" || reason === "quiet" ? "fallback" : "hook", sinceMs: 0 });
    expect(at("permission", "Claude needs your permission to use Bash")).toBe(
      "needs permission: Claude needs your permission to use Bash",
    );
    expect(at("turn_complete")).toBe("finished its turn");
    expect(at("input")).toBe("waiting for input");
    expect(at("bell")).toBe("rang the bell — may need attention");
    expect(at("quiet")).toBe("went quiet — may be waiting");
  });
});

describe("dotState", () => {
  const with_ = (status: SessionStatus) => ({ status }) as SessionInfo;
  it("separates clean exits from failures and user stops", () => {
    expect(dotState(undefined)).toBe("stopped");
    expect(dotState(with_({ state: "running" }))).toBe("running");
    expect(dotState(with_({ state: "stopping" }))).toBe("stopping");
    expect(dotState(with_({ state: "exited", code: 0, stopped: false }))).toBe("exited");
    expect(dotState(with_({ state: "exited", code: 2, stopped: false }))).toBe("failed");
    expect(dotState(with_({ state: "exited", code: null, stopped: false }))).toBe("failed");
    expect(dotState(with_({ state: "exited", code: 1, stopped: true }))).toBe("stopped");
  });
});
