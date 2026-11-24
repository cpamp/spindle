import type { Activity, Attention, SessionInfo, SessionStatus } from "../../services/sessions";

/**
 * Status dot classes: shape and colour differ, so they read without relying on colour alone.
 * `working` is a spinner; `running` (filled) is a live agent whose activity isn't known.
 */
export type DotState = "stopped" | "running" | "working" | "idle" | "stopping" | "exited" | "failed";

export function dotState(session: SessionInfo | undefined): DotState {
  if (!session) return "stopped";
  const { status } = session;
  if (status.state === "running" && session.activity === "idle") return "idle";
  if (status.state === "running" && session.activity === "working") return "working";
  if (status.state !== "exited") return status.state;
  if (status.stopped) return "stopped";
  return status.code === 0 ? "exited" : "failed";
}

/** A running session shows what it's doing when that's known (D66). */
export function statusLabel(status: SessionStatus, activity: Activity | null = null): string {
  switch (status.state) {
    case "running":
      return activity ?? "running";
    case "stopping":
      return "stopping…";
    case "exited":
      if (status.stopped) return "stopped";
      return status.code === null ? "exited" : `exited (${formatCode(status.code)})`;
  }
}

/** Why an agent needs attention. Fallback signals are worded as possibilities (Spec §7). */
export function attentionLabel(attention: Attention): string {
  const reason = {
    permission: "needs permission",
    input: "waiting for input",
    turn_complete: "finished its turn",
    bell: "rang the bell — may need attention",
    quiet: "went quiet — may be waiting",
  }[attention.reason];
  return attention.message ? `${reason}: ${attention.message}` : reason;
}

export interface SessionSummary {
  running: number;
  /** Running sessions known to be busy with a turn, or waiting at their prompt. */
  working: number;
  idle: number;
  stopping: number;
  /** Live sessions that need the user, the longest waiting first. */
  attention: SessionInfo[];
}

export function summarizeSessions(sessions: SessionInfo[]): SessionSummary {
  const live = sessions.filter((s) => s.status.state !== "exited");
  return {
    running: live.filter((s) => s.status.state === "running").length,
    working: live.filter((s) => s.status.state === "running" && s.activity === "working").length,
    idle: live.filter((s) => s.status.state === "running" && s.activity === "idle").length,
    stopping: live.filter((s) => s.status.state === "stopping").length,
    attention: live.filter((s) => s.attention).sort((a, b) => (a.attention?.sinceMs ?? 0) - (b.attention?.sinceMs ?? 0)),
  };
}

/** NTSTATUS-style codes (e.g. 0xC000013A) read better in hex. */
function formatCode(code: number): string {
  return code > 0xffff ? `0x${code.toString(16).toUpperCase()}` : String(code);
}
