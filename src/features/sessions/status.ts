import type { Attention, SessionInfo, SessionStatus } from "../../services/sessions";

/** Status dot classes: shape and colour differ, so they read without relying on colour alone. */
export type DotState = "stopped" | "running" | "stopping" | "exited" | "failed";

export function dotState(session: SessionInfo | undefined): DotState {
  if (!session) return "stopped";
  const { status } = session;
  if (status.state !== "exited") return status.state;
  if (status.stopped) return "stopped";
  return status.code === 0 ? "exited" : "failed";
}

export function statusLabel(status: SessionStatus): string {
  switch (status.state) {
    case "running":
      return "running";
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
  stopping: number;
  /** Live sessions that need the user, the longest waiting first. */
  attention: SessionInfo[];
}

export function summarizeSessions(sessions: SessionInfo[]): SessionSummary {
  const live = sessions.filter((s) => s.status.state !== "exited");
  return {
    running: live.filter((s) => s.status.state === "running").length,
    stopping: live.filter((s) => s.status.state === "stopping").length,
    attention: live.filter((s) => s.attention).sort((a, b) => (a.attention?.sinceMs ?? 0) - (b.attention?.sinceMs ?? 0)),
  };
}

/** NTSTATUS-style codes (e.g. 0xC000013A) read better in hex. */
function formatCode(code: number): string {
  return code > 0xffff ? `0x${code.toString(16).toUpperCase()}` : String(code);
}
