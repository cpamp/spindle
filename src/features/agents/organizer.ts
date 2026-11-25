// Organizer MCP status for the agent dialog: the saved preference (applies at the next launch)
// next to what the running session actually has.
import type { ProviderInfo } from "../../services/agents";
import { isLive, type SessionInfo } from "../../services/sessions";

export type OrganizerStatus = "off" | "next_launch" | "active" | "revoked" | "unsupported" | "unavailable";

export function organizerStatus(saved: boolean, provider: ProviderInfo | undefined, session: SessionInfo | undefined): OrganizerStatus {
  if (!provider?.organizerMcp) return "unsupported";
  const runtime = session && isLive(session) ? session.organizer : null;
  if (runtime === "active") return saved ? "active" : "revoked";
  if (runtime) return runtime;
  return saved ? "next_launch" : "off";
}

export const ORGANIZER_STATUS_TEXT: Record<OrganizerStatus, string> = {
  off: "Off.",
  next_launch: "On from the next launch.",
  active: "Active in the running session.",
  revoked: "Revoked: every call fails now. Restart the agent to remove the tools.",
  unsupported: "Not available for this provider: it has no per-session MCP configuration.",
  unavailable: "Unavailable: the app couldn't start its organizer endpoint. See the log.",
};
