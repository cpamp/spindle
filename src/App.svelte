<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import ContextMenu from "./components/ContextMenu.svelte";
  import QuitDialog from "./components/QuitDialog.svelte";
  import AgentDialog from "./features/agents/AgentDialog.svelte";
  import LayoutBar from "./features/layout/LayoutBar.svelte";
  import PaneGrid from "./features/layout/PaneGrid.svelte";
  import { agentOrder, buildTree } from "./features/projects/tree";
  import { matchShortcut, stepAgent, type ShortcutAction } from "./features/shortcuts/shortcuts";
  import ShortcutsDialog from "./features/shortcuts/ShortcutsDialog.svelte";
  import DeleteDialog from "./features/projects/DeleteDialog.svelte";
  import FeatureDialog from "./features/projects/FeatureDialog.svelte";
  import ProjectDialog from "./features/projects/ProjectDialog.svelte";
  import RenameDialog from "./features/projects/RenameDialog.svelte";
  import Sidebar from "./features/projects/Sidebar.svelte";
  import SettingsDialog from "./features/settings/SettingsDialog.svelte";
  import GitPanel from "./features/git/GitPanel.svelte";
  import RemoveWorktreeDialog from "./features/git/RemoveWorktreeDialog.svelte";
  import PruneDialog from "./features/git/PruneDialog.svelte";
  import WorkspaceDialog from "./features/workspaces/WorkspaceDialog.svelte";
  import { errorMessage, isLive, onAttentionActivate, quitApp, setAttentionFocus } from "./services/sessions";
  import { sessionStore } from "./state/sessions.svelte";
  import { settingsStore } from "./state/settings.svelte";
  import { treeStore } from "./state/tree.svelte";
  import { ui } from "./state/ui.svelte";

  let loadError = $state<string | null>(null);
  let confirmingQuit = $state(false);
  let quitting = $state(false);
  let quitError = $state<string | null>(null);
  let windowFocused = $state(document.hasFocus());

  const liveSessions = $derived(sessionStore.sessions.filter(isLive));
  const selected = $derived(treeStore.tree.agents.find((a) => a.id === ui.selectedAgentId));
  /** The Git panel follows a clicked workspace, else the focused pane's agent. */
  const selectedWorkspace = $derived(treeStore.tree.workspaces.find((w) => w.id === (ui.selectedWorkspaceId ?? selected?.workspaceId)));
  /** Sidebar order, for Ctrl+1..9 and Ctrl+Tab. */
  const order = $derived(agentOrder(buildTree(treeStore.tree, [])));

  // The backend flags only agents the user isn't looking at, and clears one when it is focused.
  $effect(() => {
    setAttentionFocus(windowFocused, ui.selectedAgentId).catch((e) => {
      ui.error = `Couldn't update attention focus: ${errorMessage(e)}`;
    });
  });

  // Panes showing an agent that was deleted (here or with its workspace/project) become empty.
  $effect(() => {
    if (treeStore.loaded) ui.forgetMissingAgents(new Set(treeStore.tree.agents.map((a) => a.id)));
  });

  $effect(() => {
    document.documentElement.dataset.theme = settingsStore.settings.appearance.theme;
  });

  /** Shows an agent in a pane and expands the sidebar down to it (shortcuts, notification clicks). */
  function revealAgent(agentId: string) {
    const agent = treeStore.tree.agents.find((a) => a.id === agentId);
    const workspace = treeStore.tree.workspaces.find((w) => w.id === agent?.workspaceId);
    if (!agent || !workspace) return;
    ui.reveal([workspace.projectId, workspace.featureId, workspace.id]);
    ui.select(agent.id);
    windowFocused = document.hasFocus() || windowFocused;
  }

  function runShortcut(action: ShortcutAction) {
    switch (action.kind) {
      case "agent": {
        const id = order[action.index];
        if (id) revealAgent(id);
        break;
      }
      case "cycle-agent": {
        const id = stepAgent(order, ui.selectedAgentId, action.delta);
        if (id) revealAgent(id);
        break;
      }
      case "cycle-pane":
        ui.cyclePane(action.delta);
        break;
      case "toggle-split":
        ui.toggleSplit();
        break;
      case "new-agent": {
        const workspaces = treeStore.tree.workspaces;
        const workspaceId = selectedWorkspace?.id ?? (workspaces.length === 1 ? workspaces[0]?.id : undefined);
        if (workspaceId) ui.open({ kind: "agent", workspaceId });
        else ui.error = "Select a workspace (or one of its agents) first, then press Ctrl+Shift+N again.";
        break;
      }
      case "focus-sidebar": {
        const nav = document.querySelector<HTMLElement>("nav[aria-label='Projects']");
        nav?.querySelector<HTMLElement>(".row.selected .node, .node, button")?.focus();
        break;
      }
      case "help":
        ui.open({ kind: "shortcuts" });
        break;
    }
  }

  /**
   * Capture phase, so shortcuts are seen before xterm.js. Only the chords in `matchShortcut` are
   * taken; every other key reaches the focused terminal untouched.
   */
  function onKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return;
    const action = matchShortcut(event);
    // Open dialogs, menus and the quit confirmation own the keyboard.
    if (!action || ui.dialog || ui.menu || confirmingQuit) return;
    event.preventDefault();
    event.stopPropagation();
    runShortcut(action);
  }

  onMount(() => {
    const fail = (e: unknown) => (loadError = errorMessage(e));
    const appWindow = getCurrentWindow();
    void appWindow.isFocused().then((focused) => (windowFocused = focused));
    const unlistenFocus = appWindow.onFocusChanged(({ payload }) => (windowFocused = payload));
    const unlistenActivate = onAttentionActivate(revealAgent);
    treeStore.init().catch(fail);
    sessionStore.init().catch(fail);
    settingsStore.load().catch(fail);
    // Re-check workspace folders when the user comes back (they may have restored one).
    const refresh = () => void ui.run(() => treeStore.refresh());
    window.addEventListener("focus", refresh);
    window.addEventListener("keydown", onKeydown, { capture: true });
    // Last line of defence: no failure disappears without a message.
    const unhandled = (event: PromiseRejectionEvent) => {
      ui.error = errorMessage(event.reason);
    };
    const uncaught = (event: ErrorEvent) => {
      ui.error = `Unexpected error: ${event.message}`;
    };
    window.addEventListener("unhandledrejection", unhandled);
    window.addEventListener("error", uncaught);
    // Confirm before quitting while sessions run (Spec §5). If this page isn't running, the
    // window simply closes and the backend still stops every session on exit.
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      if (liveSessions.length === 0) return;
      event.preventDefault();
      confirmingQuit = true;
    });
    return () => {
      window.removeEventListener("focus", refresh);
      window.removeEventListener("keydown", onKeydown, { capture: true });
      window.removeEventListener("unhandledrejection", unhandled);
      window.removeEventListener("error", uncaught);
      void unlisten.then((f) => f());
      void unlistenFocus.then((f) => f());
      void unlistenActivate.then((f) => f());
    };
  });

  async function confirmQuit() {
    quitting = true;
    quitError = null;
    try {
      await quitApp();
    } catch (e) {
      quitError = errorMessage(e);
      quitting = false;
    }
  }
</script>

<div class="app">
  <aside>
    <Sidebar />
  </aside>
  <main>
    <LayoutBar />
    {#if loadError || quitError || ui.error}
      <div class="error-bar" role="alert">
        <span>
          {#if loadError}Couldn't load saved data: {loadError}{:else}{quitError ?? ui.error}{/if}
        </span>
        <button
          class="dismiss"
          aria-label="Dismiss"
          onclick={() => {
            loadError = null;
            quitError = null;
            ui.error = null;
          }}>×</button>
      </div>
    {/if}
    <div class="agent-area">
      <PaneGrid />
    </div>
    {#if selectedWorkspace}
      {#key selectedWorkspace}<GitPanel workspace={selectedWorkspace} />{/key}
    {/if}
  </main>
</div>

{#if ui.menu}<ContextMenu menu={ui.menu} />{/if}

{#if ui.dialog}
  {@const d = ui.dialog}
  {#key d}
    {#if d.kind === "project"}<ProjectDialog project={d.project} />
    {:else if d.kind === "feature"}<FeatureDialog projectId={d.projectId} feature={d.feature} />
    {:else if d.kind === "workspace"}<WorkspaceDialog projectId={d.projectId} featureId={d.featureId} workspace={d.workspace} />
    {:else if d.kind === "agent"}<AgentDialog workspaceId={d.workspaceId} agent={d.agent} />
    {:else if d.kind === "rename"}<RenameDialog target={d.target} />
    {:else if d.kind === "delete"}<DeleteDialog target={d.target} />
    {:else if d.kind === "remove-worktree"}<RemoveWorktreeDialog workspace={d.workspace} />
    {:else if d.kind === "prune-worktrees"}<PruneDialog projectId={d.projectId} paths={d.paths} />
    {:else if d.kind === "settings"}<SettingsDialog />
    {:else if d.kind === "shortcuts"}<ShortcutsDialog />
    {/if}
  {/key}
{/if}

{#if confirmingQuit && liveSessions.length > 0}
  <QuitDialog
    sessions={liveSessions}
    {quitting}
    onConfirm={confirmQuit}
    onCancel={() => (confirmingQuit = false)}
  />
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 280px 1fr;
    height: 100vh;
  }
  aside {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    background: var(--panel);
    border-right: 1px solid var(--border);
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .agent-area { flex: 1; min-height: 0; }
  .error-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
    color: var(--danger);
    background: var(--panel);
    border-bottom: 1px solid var(--danger);
  }
  .error-bar span {
    flex: 1;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .dismiss {
    flex: none;
    padding: 0 var(--space-2);
    background: none;
    border: 0;
  }
</style>
