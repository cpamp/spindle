import type { SessionStatus } from "../../services/sessions";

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

/** NTSTATUS-style codes (e.g. 0xC000013A) read better in hex. */
function formatCode(code: number): string {
  return code > 0xffff ? `0x${code.toString(16).toUpperCase()}` : String(code);
}
