import { describe, expect, it } from "vitest";
import type { ProviderInfo } from "../../services/agents";
import type { OrganizerState, SessionInfo, SessionStatus } from "../../services/sessions";
import { organizerStatus } from "./organizer";

const provider = (organizerMcp: boolean): ProviderInfo => ({ id: "claude_code", displayName: "Claude Code", sessionIds: "assigned", organizerMcp });
const session = (organizer: OrganizerState | null, status: SessionStatus = { state: "running" }): SessionInfo => ({
  id: 1, agentId: "a", status, title: "a", providerSessionId: null, provider: "claude_code", program: "claude",
  args: [], cwd: "C:/", pid: 1, attention: null, activity: null, usage: null, organizer, startedAtMs: 0,
});

describe("organizerStatus", () => {
  it("shows the saved preference while nothing runs with it", () => {
    expect(organizerStatus(false, provider(true), undefined)).toBe("off");
    expect(organizerStatus(true, provider(true), undefined)).toBe("next_launch");
    // Enabled while running: the session started without it.
    expect(organizerStatus(true, provider(true), session(null))).toBe("next_launch");
    // A finished session's state doesn't count.
    expect(organizerStatus(true, provider(true), session("active", { state: "exited", code: 0, stopped: true }))).toBe("next_launch");
  });

  it("shows what the running session has", () => {
    expect(organizerStatus(true, provider(true), session("active"))).toBe("active");
    expect(organizerStatus(false, provider(true), session("revoked"))).toBe("revoked");
    // Turned back on after a revoke: still revoked until restarted.
    expect(organizerStatus(true, provider(true), session("revoked"))).toBe("revoked");
    expect(organizerStatus(true, provider(true), session("unavailable"))).toBe("unavailable");
    // Saved off but the snapshot predates the revoke.
    expect(organizerStatus(false, provider(true), session("active"))).toBe("revoked");
  });

  it("is unsupported for providers without per-session MCP", () => {
    expect(organizerStatus(false, provider(false), undefined)).toBe("unsupported");
    expect(organizerStatus(true, undefined, session("unsupported"))).toBe("unsupported");
  });
});
