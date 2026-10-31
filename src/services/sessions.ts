// Typed wrappers over the session commands in src-tauri/src/commands/sessions.rs.

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SessionStatus =
  | { state: "running" }
  | { state: "stopping" }
  | { state: "exited"; code: number | null; stopped: boolean };

export interface SessionInfo {
  id: number;
  title: string;
  provider: "custom";
  program: string;
  args: string[];
  cwd: string;
  pid: number | null;
  status: SessionStatus;
  startedAtMs: number;
}

export interface NewSession {
  executable: string;
  args: string[];
  cwd: string;
  title?: string;
  cols: number;
  rows: number;
}

export interface AttachInfo {
  subscriber: number;
  replayEnd: number;
}

export const createSession = (request: NewSession) =>
  invoke<SessionInfo>("create_session", { request });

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

export const onSessionsChanged = (handler: (sessions: SessionInfo[]) => void): Promise<UnlistenFn> =>
  listen<SessionInfo[]>("sessions-changed", (event) => handler(event.payload));

export const isLive = (session: SessionInfo) => session.status.state !== "exited";

/** Errors from commands arrive as user-readable strings. */
export const errorMessage = (error: unknown) =>
  typeof error === "string" ? error : error instanceof Error ? error.message : String(error);
