// Which start actions an agent offers, and what to tell the user about resuming.

import type { Agent, ProviderInfo } from "../../services/agents";
import type { Workspace } from "../../services/projects";

export interface StartOptions {
  canStart: boolean;
  canResume: boolean;
  /** Why something isn't offered, or what a start will do. */
  note: string | null;
}

export function startOptions(
  agent: Agent,
  provider: ProviderInfo | undefined,
  workspace: Workspace | undefined,
  live: boolean,
): StartOptions {
  if (live) return { canStart: false, canResume: false, note: null };
  if (!workspace) return { canStart: false, canResume: false, note: "This agent's workspace no longer exists." };
  if (workspace.missing) {
    return {
      canStart: false,
      canResume: false,
      note: `The workspace folder ${workspace.path} is missing. Restore it, or change the folder with Edit workspace.`,
    };
  }
  const name = provider?.displayName ?? agent.provider;
  switch (provider?.sessionIds ?? "unsupported") {
    case "unsupported":
      return { canStart: true, canResume: false, note: `${name} can't resume sessions; every start is a new session.` };
    case "manual":
      return agent.lastProviderSessionId
        ? { canStart: true, canResume: true, note: null }
        : {
            canStart: true,
            canResume: false,
            note: `${name} doesn't report its session ID to the app, so it starts a new session. To resume a conversation, enter its session ID in Edit agent.`,
          };
    case "reported":
      return {
        canStart: true,
        canResume: agent.lastProviderSessionId !== null,
        note: agent.lastProviderSessionId ? null : "Trust the organizer's SessionStart hook in Codex /hooks to save the conversation ID when its first prompt starts. You can also enter a saved conversation's ID in Edit agent.",
      };
    case "assigned":
      return { canStart: true, canResume: agent.lastProviderSessionId !== null, note: null };
  }
}
