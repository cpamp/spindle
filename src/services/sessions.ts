// Typed wrappers over the session commands in src-tauri/src/commands/sessions.rs.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SessionStatus =
  | { state: "running" }
  | { state: "stopping" }
  | { state: "exited"; code: number | null; stopped: boolean };

/** Hook events are confirmed by the provider; fallbacks (bell, quiet) are best-effort. */
export type AttentionReason = "permission" | "input" | "turn_complete" | "bell" | "quiet";
export type AttentionStrength = "hook" | "fallback";
export interface Attention {
  reason: AttentionReason;
  strength: AttentionStrength;
  message: string | null;
  sinceMs: number;
}

export type Activity = "working" | "idle";

/** Organizer MCP for one launch (not the saved preference, which applies at the next launch). */
export type OrganizerState = "active" | "revoked" | "unsupported" | "unavailable";

/** Context and plan usage from Claude Code's status line; any field can be missing. */
export interface Usage {
  contextUsed: number | null;
  contextSize: number | null;
  contextPercent: number | null;
  fiveHourPercent: number | null;
  sevenDayPercent: number | null;
}

export interface SessionInfo {
  id: number;
  title: string;
  agentId: string | null;
  providerSessionId: string | null;
  provider: import("./agents").ProviderId;
  program: string;
  args: string[];
  cwd: string;
  pid: number | null;
  status: SessionStatus;
  /** Set while a running session needs the user (Spec §7). */
  attention: Attention | null;
  /** Whether a running agent is busy with a turn; null until there's evidence either way (D66). */
  activity: Activity | null;
  /** Last reported usage while running; only Claude Code reports it. */
  usage: Usage | null;
  /** Set while running if the agent had Organizer MCP enabled at launch. */
  organizer: OrganizerState | null;
  startedAtMs: number;
}

export interface AttachInfo {
  subscriber: number;
  replayEnd: number;
}

export const listSessions = () => invoke<SessionInfo[]>("list_sessions");

export const attachSession = (id: number, onOutput: Channel<ArrayBuffer>) =>
  invoke<AttachInfo>("attach_session", { id, onOutput });

export const detachSession = (id: number, subscriber: number) =>
  invoke<void>("detach_session", { id, subscriber });

export const ackOutput = (id: number, subscriber: number, offset: number) =>
  invoke<void>("ack_output", { id, subscriber, offset });

export const writeInput = (id: number, data: string) =>
  invoke<void>("write_input", { id, data });

export const writeInputBytes = (id: number, data: number[]) =>
  invoke<void>("write_input_bytes", { id, data });

export const resizeSession = (id: number, cols: number, rows: number) =>
  invoke<void>("resize_session", { id, cols, rows });

export const stopSession = (id: number) => invoke<void>("stop_session", { id });

export const closeSession = (id: number) => invoke<void>("close_session", { id });

export const quitApp = () => invoke<void>("quit_app");

/** What the user is looking at; focusing an agent clears its attention. */
export const setAttentionFocus = (windowFocused: boolean, agentId: string | null) =>
  invoke<void>("set_attention_focus", { windowFocused, agentId });

/** A notification was clicked; the payload is the agent ID. */
export const onAttentionActivate = (handler: (agentId: string) => void): Promise<UnlistenFn> =>
  listen<string>("attention-activate", (event) => handler(event.payload));

export const onSessionsChanged = (handler: (sessions: SessionInfo[]) => void): Promise<UnlistenFn> =>
  listen<SessionInfo[]>("sessions-changed", (event) => handler(event.payload));

export const isLive = (session: SessionInfo) => session.status.state !== "exited";

/** Errors from commands arrive as user-readable strings. */
export const errorMessage = (error: unknown) =>
  typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
