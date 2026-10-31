// Agent lifecycle actions shared by the sidebar menu and the agent panel.

import { startAgent, type StartMode } from "../../services/agents";
import { stopSession } from "../../services/sessions";
import { treeStore } from "../../state/tree.svelte";
import { ui } from "../../state/ui.svelte";

export const start = (agentId: string, mode: StartMode) =>
  ui.run(async () => {
    ui.select(agentId);
    try {
      await startAgent(agentId, mode);
    } finally {
      // A start records the provider session ID; a failed start may reveal a missing folder.
      await treeStore.refresh();
    }
  });

export const stop = (sessionId: number) => ui.run(() => stopSession(sessionId));
