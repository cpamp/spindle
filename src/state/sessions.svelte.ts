// Running and finished sessions. The backend owns the truth; this mirrors its events.

import { listSessions, onSessionsChanged, type SessionInfo } from "../services/sessions";

class SessionStore {
  sessions = $state<SessionInfo[]>([]);

  async init(): Promise<void> {
    let eventSeen = false;
    await onSessionsChanged((list) => {
      eventSeen = true;
      this.sessions = list;
    });
    const list = await listSessions();
    // An event that arrived meanwhile is at least as new as this response.
    if (!eventSeen) this.sessions = list;
  }

  /** The agent's newest session; a replaced one may linger briefly while it closes. */
  forAgent(agentId: string): SessionInfo | undefined {
    return this.sessions.filter((s) => s.agentId === agentId).at(-1);
  }
}

export const sessionStore = new SessionStore();
