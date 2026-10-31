// Session list and the active session. The backend owns the truth; this mirrors its events.

import { listSessions, onSessionsChanged, type SessionInfo } from "../services/sessions";

const ACTIVE_KEY = "active-session";

class SessionStore {
  sessions = $state<SessionInfo[]>([]);
  activeId = $state<number | null>(null);

  active = $derived(this.sessions.find((s) => s.id === this.activeId) ?? null);

  async init(): Promise<void> {
    let eventSeen = false;
    await onSessionsChanged((list) => {
      eventSeen = true;
      this.apply(list);
    });
    const list = await listSessions();
    // An event that arrived meanwhile is at least as new as this response.
    if (!eventSeen) this.apply(list);
    // After a webview reload, return to the session that was showing.
    const saved = Number(readStorage(ACTIVE_KEY));
    if (this.sessions.some((s) => s.id === saved)) this.activeId = saved;
  }

  select(id: number | null): void {
    this.activeId = id;
    writeStorage(ACTIVE_KEY, id === null ? null : String(id));
  }

  private apply(list: SessionInfo[]): void {
    this.sessions = list;
    if (!list.some((s) => s.id === this.activeId)) {
      this.select(list.at(-1)?.id ?? null);
    }
  }
}

function readStorage(key: string): string | null {
  try {
    return sessionStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null): void {
  try {
    if (value === null) sessionStorage.removeItem(key);
    else sessionStorage.setItem(key, value);
  } catch {
    // Storage unavailable: losing the remembered tab is harmless.
  }
}

export const sessionStore = new SessionStore();
