<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import ContextMenu from "./components/ContextMenu.svelte";
  import QuitDialog from "./components/QuitDialog.svelte";
  import AgentDialog from "./features/agents/AgentDialog.svelte";
  import PaneGrid from "./features/layout/PaneGrid.svelte";
  import { agentOrder, buildTree } from "./features/projects/tree";
  import { matchShortcut, stepAgent, type ShortcutAction } from "./features/shortcuts/shortcuts";
  import ShortcutsDialog from "./features/shortcuts/ShortcutsDialog.svelte";
  import DeleteDialog from "./features/projects/DeleteDialog.svelte";
  import AddToFeatureDialog from "./features/projects/AddToFeatureDialog.svelte";
  import FeatureDialog from "./features/projects/FeatureDialog.svelte";
  import ProjectDialog from "./features/projects/ProjectDialog.svelte";
  import RepoDialog from "./features/projects/RepoDialog.svelte";
  import RenameDialog from "./features/projects/RenameDialog.svelte";
  import Sidebar from "./features/projects/Sidebar.svelte";
  import SettingsView from "./features/settings/SettingsView.svelte";
  import GitSidebar from "./features/git/GitSidebar.svelte";
  import ReviewView from "./features/git/ReviewView.svelte";
  import ModeStrip from "./components/ModeStrip.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import RemoveWorktreeDialog from "./features/git/RemoveWorktreeDialog.svelte";
  import PruneDialog from "./features/git/PruneDialog.svelte";
  import WorkspaceDialog from "./features/workspaces/WorkspaceDialog.svelte";
  import { errorMessage, isLive, onAttentionActivate, quitApp, setAttentionFocus } from "./services/sessions";
  import { gitStore } from "./state/git.svelte";
  import { sessionStore } from "./state/sessions.svelte";
  import { settingsStore } from "./state/settings.svelte";
  import { treeStore } from "./state/tree.svelte";
  import { readStorage, writeStorage } from "./state/storage";
  import { ui } from "./state/ui.svelte";

  let loadError = $state<string | null>(null);
  let confirmingQuit = $state(false);
  let quitting = $state(false);
  let checkingQuit = false;
  let quitError = $state<string | null>(null);
  let windowFocused = $state(document.hasFocus());

  // Sidebar width: dragged from its right edge (double-click resets), remembered across launches.
  const SIDEBAR_KEY = "sidebar-width";
  const SIDEBAR_DEFAULT = 280;
  const clampSidebar = (width: number) => Math.round(Math.min(Math.max(width, 180), Math.max(180, window.innerWidth * 0.6)));
  let sidebarWidth = $state(clampSidebar(Number(readStorage("local", SIDEBAR_KEY)) || SIDEBAR_DEFAULT));
  let resizing = $state(false);

  function setSidebarWidth(width: number) {
    sidebarWidth = clampSidebar(width);
    writeStorage("local", SIDEBAR_KEY, String(sidebarWidth));
  }

  function beginResize(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth = sidebarWidth;
    resizing = true;
    const move = (e: PointerEvent) => setSidebarWidth(startWidth + e.clientX - startX);
    const end = () => {
      resizing = false;
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", end);
      handle.removeEventListener("pointercancel", end);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", end);
    handle.addEventListener("pointercancel", end);
  }

  function resizeByKey(event: KeyboardEvent) {
    const step = event.shiftKey ? 40 : 10;
    if (event.key === "ArrowLeft") setSidebarWidth(sidebarWidth - step);
    else if (event.key === "ArrowRight") setSidebarWidth(sidebarWidth + step);
    else return;
    event.preventDefault();
  }

  const liveSessions = $derived(sessionStore.sessions.filter(isLive));
  const selected = $derived(treeStore.tree.agents.find((a) => a.id === ui.selectedAgentId));
  /** The workspace in the Git tab, else a clicked one, else the selected agent's. */
  const selectedWorkspace = $derived(treeStore.tree.workspaces.find((w) => w.id === (ui.focusedWorkspaceId ?? selected?.workspaceId)));
  /** Sidebar order, for Ctrl+1..9 and Ctrl+Tab. */
  const order = $derived(agentOrder(buildTree(treeStore.tree, [])));

  // The backend flags only agents the user isn't looking at, and clears one when it is focused.
  // The Settings tab shows no agent, though the selection stays for the status bar and shortcuts.
  $effect(() => {
    setAttentionFocus(windowFocused, ui.settingsOpen ? null : ui.selectedAgentId).catch((e) => {
      ui.error = `Couldn't update attention focus: ${errorMessage(e)}`;
    });
  });

  // Panes showing an agent or workspace that was deleted (here or with its repo) become empty.
  $effect(() => {
    if (!treeStore.loaded) return;
    ui.upgradeProjectLocks(new Set(treeStore.tree.repos.map((r) => r.id)));
    const agents = new Set(treeStore.tree.agents.map((a) => a.id));
    ui.forgetMissingAgents(agents);
    ui.forgetMissingReview(new Set(treeStore.tree.workspaces.map((w) => w.id)), agents);
  });

  $effect(() => {
    document.documentElement.dataset.theme = settingsStore.settings.appearance.theme;
  });

  /** Shows an agent in a pane and expands the sidebar down to it (shortcuts, notification clicks). */
  function revealAgent(agentId: string) {
    const agent = treeStore.tree.agents.find((a) => a.id === agentId);
    const workspace = treeStore.tree.workspaces.find((w) => w.id === agent?.workspaceId);
    if (!agent || !workspace) return;
    ui.reveal(treeStore.pathTo(workspace));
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
      // The panes are hidden in the other tabs; these would change them unseen.
      case "cycle-pane":
        if (ui.panesVisible) ui.cyclePane(action.delta);
        break;
      case "toggle-split":
        if (ui.panesVisible) ui.toggleSplit();
        break;
      case "split-right":
        if (ui.panesVisible) ui.splitFocused("right");
        break;
      case "split-down":
        if (ui.panesVisible) ui.splitFocused("bottom");
        break;
      case "toggle-lock":
        if (ui.panesVisible) ui.toggleLock(ui.layout.focused);
        break;
      case "toggle-review":
        if (ui.review) ui.closeReview();
        else ui.openGit(selectedWorkspace);
        break;
      case "new-agent": {
        const workspaces = treeStore.tree.workspaces;
        const workspaceId = selectedWorkspace?.id ?? (workspaces.length === 1 ? workspaces[0]?.id : undefined);
        if (workspaceId) ui.open({ kind: "agent", workspaceId });
        else ui.error = "Select a workspace (or one of its agents) first, then press Ctrl+Shift+N again.";
        break;
      }
      case "focus-sidebar": {
        const nav = document.querySelector<HTMLElement>("aside nav");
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
    const gitConnection = gitStore.connect().catch((e) => { ui.error = errorMessage(e); });
    // Query the backend even if the pane was closed or its last event hasn't arrived yet.
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      event.preventDefault();
      if (quitting || confirmingQuit || checkingQuit) return;
      checkingQuit = true;
      void gitStore.refresh().then((operations) => {
        if (liveSessions.length || operations.length) confirmingQuit = true;
        else void confirmQuit();
      }).catch((e) => { quitError = errorMessage(e); }).finally(() => { checkingQuit = false; });
    });
    return () => {
      window.removeEventListener("focus", refresh);
      window.removeEventListener("keydown", onKeydown, { capture: true });
      window.removeEventListener("unhandledrejection", unhandled);
      window.removeEventListener("error", uncaught);
      void gitConnection.then((stop) => stop?.());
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

<div class="app" class:no-sidebar={ui.settingsOpen} class:resizing style:--sidebar-width="{sidebarWidth}px">
  <ModeStrip onGit={() => ui.openGit(selectedWorkspace)} />
  {#if !ui.settingsOpen}
    <aside>
      {#if ui.review}<GitSidebar review={ui.review} />{:else}<Sidebar />{/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="resize-handle"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize sidebar"
        aria-valuenow={sidebarWidth}
        tabindex="0"
        title="Drag to resize; double-click to reset"
        onpointerdown={beginResize}
        ondblclick={() => setSidebarWidth(SIDEBAR_DEFAULT)}
        onkeydown={resizeByKey}
      ></div>
    </aside>
  {/if}
  <main>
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
    <!-- Hidden, not removed: leaving another tab mustn't re-attach and replay every terminal. -->
    <div class="agent-area" class:hidden={!ui.panesVisible}>
      <PaneGrid />
    </div>
    {#if ui.review}
      <div class="agent-area">
        <ReviewView review={ui.review} />
      </div>
    {/if}
    <div class="agent-area" class:hidden={!ui.settingsOpen}>
      <SettingsView />
    </div>
  </main>
  <StatusBar workspace={selectedWorkspace} onReveal={revealAgent} />
</div>

{#if ui.menu}<ContextMenu menu={ui.menu} />{/if}

{#if ui.dialog}
  {@const d = ui.dialog}
  {#key d}
    {#if d.kind === "project"}<ProjectDialog />
    {:else if d.kind === "repo"}<RepoDialog repo={d.repo} projectId={d.projectId} />
    {:else if d.kind === "feature"}<FeatureDialog projectId={d.projectId} repoIds={d.repoIds} />
    {:else if d.kind === "add-to-feature"}<AddToFeatureDialog feature={d.feature} repo={d.repo} />
    {:else if d.kind === "workspace"}<WorkspaceDialog repoId={d.repoId} featureId={d.featureId} workspace={d.workspace} />
    {:else if d.kind === "agent"}<AgentDialog workspaceId={d.workspaceId} agent={d.agent} />
    {:else if d.kind === "rename"}<RenameDialog target={d.target} />
    {:else if d.kind === "delete"}<DeleteDialog target={d.target} />
    {:else if d.kind === "remove-worktree"}<RemoveWorktreeDialog workspace={d.workspace} />
    {:else if d.kind === "prune-worktrees"}<PruneDialog repoId={d.repoId} paths={d.paths} />
    {:else if d.kind === "shortcuts"}<ShortcutsDialog />
    {/if}
  {/key}
{/if}

{#if confirmingQuit}
  <QuitDialog
    sessions={liveSessions}
    operations={gitStore.operations}
    {quitting}
    onConfirm={confirmQuit}
    onCancel={() => (confirmingQuit = false)}
  />
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 44px var(--sidebar-width, 280px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto;
    height: 100vh;
  }
  .app.no-sidebar {
    grid-template-columns: 44px minmax(0, 1fr);
  }
  .app.resizing {
    cursor: col-resize;
    user-select: none;
  }
  /* Terminals and iframes would otherwise swallow the drag's pointer events. */
  .app.resizing main {
    pointer-events: none;
  }
  .resize-handle {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    width: 5px;
    cursor: col-resize;
    touch-action: none;
  }
  .resize-handle:hover,
  .resize-handle:focus-visible,
  .app.resizing .resize-handle {
    background: var(--accent);
    outline: none;
  }
  aside {
    position: relative;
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
  .agent-area.hidden { display: none; }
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
