<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import ContextMenu from "./components/ContextMenu.svelte";
  import QuitDialog from "./components/QuitDialog.svelte";
  import AgentDialog from "./features/agents/AgentDialog.svelte";
  import AgentPanel from "./features/agents/AgentPanel.svelte";
  import DeleteDialog from "./features/projects/DeleteDialog.svelte";
  import FeatureDialog from "./features/projects/FeatureDialog.svelte";
  import ProjectDialog from "./features/projects/ProjectDialog.svelte";
  import RenameDialog from "./features/projects/RenameDialog.svelte";
  import Sidebar from "./features/projects/Sidebar.svelte";
  import SettingsDialog from "./features/settings/SettingsDialog.svelte";
  import WorkspaceDialog from "./features/workspaces/WorkspaceDialog.svelte";
  import { errorMessage, isLive, quitApp } from "./services/sessions";
  import { sessionStore } from "./state/sessions.svelte";
  import { settingsStore } from "./state/settings.svelte";
  import { treeStore } from "./state/tree.svelte";
  import { ui } from "./state/ui.svelte";

  let loadError = $state<string | null>(null);
  let confirmingQuit = $state(false);
  let quitting = $state(false);
  let quitError = $state<string | null>(null);

  const liveSessions = $derived(sessionStore.sessions.filter(isLive));
  const selected = $derived(treeStore.tree.agents.find((a) => a.id === ui.selectedAgentId));

  onMount(() => {
    const fail = (e: unknown) => (loadError = errorMessage(e));
    treeStore.init().catch(fail);
    sessionStore.init().catch(fail);
    settingsStore.load().catch(fail);
    // Re-check workspace folders when the user comes back (they may have restored one).
    const refresh = () => void treeStore.refresh().catch(() => {});
    window.addEventListener("focus", refresh);
    // Confirm before quitting while sessions run (Spec §5). If this page isn't running, the
    // window simply closes and the backend still stops every session on exit.
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      if (liveSessions.length === 0) return;
      event.preventDefault();
      confirmingQuit = true;
    });
    return () => {
      window.removeEventListener("focus", refresh);
      void unlisten.then((f) => f());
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
    {#if loadError}<p class="error" role="alert">Couldn't load saved data: {loadError}</p>{/if}
    {#if quitError}<p class="error" role="alert">{quitError}</p>{/if}
    {#if ui.error && !selected}
      <p class="error" role="alert">{ui.error} <button onclick={() => (ui.error = null)}>Dismiss</button></p>
    {/if}
  </aside>
  <main>
    {#if selected}
      {#key selected.id}
        <AgentPanel agent={selected} />
      {/key}
    {:else}
      <div class="placeholder">
        {treeStore.tree.agents.length > 0
          ? "Select an agent."
          : "Create a project, then add an agent to a workspace (right-click a workspace)."}
      </div>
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
    {:else if d.kind === "settings"}<SettingsDialog />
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
  aside .error {
    padding: 6px 12px;
  }
  main {
    min-width: 0;
    min-height: 0;
  }
  .placeholder {
    display: grid;
    place-items: center;
    height: 100%;
    color: var(--muted);
    background: var(--terminal-bg);
  }
</style>
