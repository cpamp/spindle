<script lang="ts">
  import { tick } from "svelte";
  import { sessionStore } from "../../state/sessions.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import { referenceTerminals } from "../../terminal/references";
  import { formatReference, type ChangeReference } from "./references";

  let { workspaceId, repoRoot, reference, label = "Send" }: {
    workspaceId: string;
    repoRoot: string;
    reference: ChangeReference;
    label?: string;
  } = $props();

  let sending = $state(false);
  const targets = $derived(treeStore.tree.agents.filter((agent) =>
    agent.workspaceId === workspaceId && sessionStore.forAgent(agent.id)?.status.state === "running",
  ));
  const reason = $derived(targets.length ? "Add this reference to an agent's prompt without submitting" : "No running agents in this workspace");

  async function send(agentId: string, sessionId: number, ref: ChangeReference, root: string) {
    sending = true;
    await ui.run(async () => {
      const session = sessionStore.forAgent(agentId);
      const stillRunning = () => {
        const current = sessionStore.forAgent(agentId);
        return current?.id === sessionId && current.status.state === "running"
          && treeStore.tree.agents.some((a) => a.id === agentId && a.workspaceId === workspaceId);
      };
      if (!session || !stillRunning()) throw new Error("That agent is no longer running in this workspace.");
      const text = formatReference(ref, root, session.cwd);
      ui.dockAgent(agentId);
      await tick(); // Let AgentPanel mount TerminalView and register the session handle.
      await referenceTerminals.paste(sessionId, text, stillRunning);
    });
    sending = false;
  }

  function choose(event: MouseEvent) {
    // Capture the file, selection and sessions now; a refresh while the menu is open mustn't change it.
    const ref = reference;
    const root = repoRoot;
    const items = targets.flatMap((agent) => {
      const session = sessionStore.forAgent(agent.id);
      return session ? [{ label: agent.name, action: () => void send(agent.id, session.id, ref, root) }] : [];
    });
    if (items.length === 1) items[0]!.action();
    else if (items.length > 1) {
      const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
      ui.menu = { x: rect.left, y: rect.bottom, items };
    }
  }
</script>

<button disabled={sending || !targets.length} title={reason} aria-label="{label} to agent: {reason}" onclick={choose}>
  {sending ? "Sending…" : label}
</button>

<style>
  button {
    flex: none;
    padding: 0 var(--space-2);
    font: inherit;
    font-size: 11px;
    line-height: 1.5;
    white-space: nowrap;
  }
</style>
