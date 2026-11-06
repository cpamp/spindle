import { describe, expect, it } from "vitest";
import type { SessionInfo, SessionStatus } from "../../services/sessions";
import { attentionLabel, dotState, statusLabel, summarizeSessions } from "./status";

describe("summarizeSessions", () => {
  const session = (id: number, status: SessionStatus, sinceMs?: number, activity: SessionInfo["activity"] = null) =>
    ({
      id,
      status,
      activity,
      attention: sinceMs === undefined ? null : { reason: "input", strength: "hook", message: null, sinceMs },
    }) as SessionInfo;

  it("counts live sessions and lists attention with the longest waiting first", () => {
    const summary = summarizeSessions([
      session(1, { state: "running" }, 20),
      session(2, { state: "running" }, 10),
      session(3, { state: "running" }),
      session(4, { state: "stopping" }),
    ]);
    expect(summary.running).toBe(3);
    expect(summary.stopping).toBe(1);
    expect(summary.attention.map((s) => s.id)).toEqual([2, 1]);
  });

  it("counts working and idle running sessions, leaving unknown ones out", () => {
    const summary = summarizeSessions([
      session(1, { state: "running" }, undefined, "working"),
      session(2, { state: "running" }, undefined, "idle"),
      session(3, { state: "running" }, undefined, "idle"),
      session(4, { state: "running" }),
      session(5, { state: "stopping" }, undefined, "working"),
    ]);
    expect(summary).toMatchObject({ running: 4, working: 1, idle: 2, stopping: 1 });
  });

  it("ignores finished sessions, even with attention left on them", () => {
    const summary = summarizeSessions([session(1, { state: "exited", code: 0, stopped: false }, 10)]);
    expect(summary).toEqual({ running: 0, working: 0, idle: 0, stopping: 0, attention: [] });
  });
});

describe("statusLabel", () => {
  it("labels each state", () => {
    expect(statusLabel({ state: "running" })).toBe("running");
    expect(statusLabel({ state: "running" }, "working")).toBe("working");
    expect(statusLabel({ state: "running" }, "idle")).toBe("idle");
    expect(statusLabel({ state: "stopping" }, "working")).toBe("stopping…");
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
  const with_ = (status: SessionStatus, activity: SessionInfo["activity"] = null) => ({ status, activity }) as SessionInfo;
  it("separates clean exits from failures and user stops", () => {
    expect(dotState(undefined)).toBe("stopped");
    expect(dotState(with_({ state: "running" }))).toBe("running");
    expect(dotState(with_({ state: "running" }, "working"))).toBe("running");
    expect(dotState(with_({ state: "running" }, "idle"))).toBe("idle");
    expect(dotState(with_({ state: "stopping" }))).toBe("stopping");
    expect(dotState(with_({ state: "exited", code: 0, stopped: false }))).toBe("exited");
    expect(dotState(with_({ state: "exited", code: 2, stopped: false }))).toBe("failed");
    expect(dotState(with_({ state: "exited", code: null, stopped: false }))).toBe("failed");
    expect(dotState(with_({ state: "exited", code: 1, stopped: true }))).toBe("stopped");
  });
});
