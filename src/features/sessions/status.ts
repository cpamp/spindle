import type { Attention, SessionStatus } from "../../services/sessions";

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

/** NTSTATUS-style codes (e.g. 0xC000013A) read better in hex. */
function formatCode(code: number): string {
  return code > 0xffff ? `0x${code.toString(16).toUpperCase()}` : String(code);
}
