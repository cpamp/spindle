<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import QuitDialog from "./components/QuitDialog.svelte";
  import NewSessionForm from "./features/sessions/NewSessionForm.svelte";
  import SessionList from "./features/sessions/SessionList.svelte";
  import { errorMessage, isLive, quitApp } from "./services/sessions";
  import { sessionStore } from "./state/sessions.svelte";
  import TerminalView from "./terminal/TerminalView.svelte";

  let loadError = $state<string | null>(null);
  let confirmingQuit = $state(false);
  let quitting = $state(false);
  let quitError = $state<string | null>(null);

  const liveSessions = $derived(sessionStore.sessions.filter(isLive));

  onMount(() => {
    sessionStore.init().catch((e) => (loadError = errorMessage(e)));
    // Confirm before quitting while sessions run (Spec §5). If this page isn't running, the
    // window simply closes and the backend still stops every session on exit.
    const unlisten = getCurrentWindow().onCloseRequested((event) => {
      if (liveSessions.length === 0) return;
      event.preventDefault();
      confirmingQuit = true;
    });
    return () => void unlisten.then((f) => f());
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
    <NewSessionForm />
    <SessionList />
    {#if loadError}<p class="error" role="alert">Couldn't load sessions: {loadError}</p>{/if}
    {#if quitError}<p class="error" role="alert">{quitError}</p>{/if}
  </aside>
  <main>
    {#if sessionStore.activeId !== null}
      {#key sessionStore.activeId}
        <TerminalView sessionId={sessionStore.activeId} />
      {/key}
    {:else}
      <div class="placeholder">Start a session to see its terminal here.</div>
    {/if}
  </main>
</div>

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
    grid-template-columns: 260px 1fr;
    height: 100vh;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 10px;
    overflow-y: auto;
    background: var(--panel);
    border-right: 1px solid var(--border);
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
  .error {
    margin: 0;
    color: var(--danger);
  }
</style>
