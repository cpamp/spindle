// Typed wrappers over src-tauri/src/commands/agents.rs.
import { invoke } from "@tauri-apps/api/core";
import type { SessionInfo } from "./sessions";

export type ProviderId = "custom" | "claude_code" | "codex" | "cursor";
/** assigned: ID chosen at launch; reported: captured from hooks; manual: user-entered ID. */
export type SessionIdSupport = "assigned" | "reported" | "manual" | "unsupported";
export interface ProviderInfo {
  id: ProviderId;
  displayName: string;
  sessionIds: SessionIdSupport;
  /** The CLI can be given the Organizer MCP server for a session. */
  organizerMcp: boolean;
}
export interface Agent {
  id: string;
  name: string;
  provider: ProviderId;
  workspaceId: string;
  executable: string | null;
  extraArgs: string[];
  envOverrides: Record<string, string>;
  lastProviderSessionId: string | null;
  notificationsEnabled: boolean;
  /** Organizer MCP from the agent's next launch. */
  organizerMcpEnabled: boolean;
  /** The agent that started this one through Organizer MCP. */
  createdByAgentId: string | null;
}
export interface NewAgent {
  name: string;
  provider: ProviderId;
  workspaceId: string;
  executable: string | null;
  extraArgs: string[];
  envOverrides: Record<string, string>;
  organizerMcpEnabled: boolean;
}
export interface AgentUpdate {
  name: string;
  executable: string | null;
  extraArgs: string[];
  envOverrides: Record<string, string>;
  lastProviderSessionId: string | null;
  notificationsEnabled: boolean;
  organizerMcpEnabled: boolean;
}
export type StartMode = "new" | "resume";

export const listProviders = () => invoke<ProviderInfo[]>("list_providers");
export const createAgent = (request: NewAgent) => invoke<Agent>("create_agent", { request });
export const updateAgent = (id: string, update: AgentUpdate) =>
  invoke<Agent>("update_agent", { id, update });
export const startAgent = (id: string, mode: StartMode) =>
  invoke<SessionInfo>("start_agent", { id, mode });
export const removeAgent = (id: string) => invoke<void>("remove_agent", { id });

export const agentUpdate = (agent: Agent): AgentUpdate => ({
  name: agent.name,
  executable: agent.executable,
  extraArgs: agent.extraArgs,
  envOverrides: agent.envOverrides,
  lastProviderSessionId: agent.lastProviderSessionId,
  notificationsEnabled: agent.notificationsEnabled,
  organizerMcpEnabled: agent.organizerMcpEnabled,
});
