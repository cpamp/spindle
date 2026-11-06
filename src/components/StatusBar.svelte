<script lang="ts">
  // The bar along the bottom of the window. Its height is fixed, so nothing here moves the panes.
  import { attentionLabel, summarizeSessions } from "../features/sessions/status";
  import { watchWorkspace } from "../features/git/refresh";
  import { workspaceDetail, type WorkspaceStatus } from "../features/git/workspaceList";
  import { workspaceGit, type GitOperation } from "../services/git";
  import type { Workspace } from "../services/projects";
  import { gitStore } from "../state/git.svelte";
  import { sessionStore } from "../state/sessions.svelte";
  import { ui } from "../state/ui.svelte";

  let { workspace, onReveal }: { workspace: Workspace | undefined; onReveal: (agentId: string) => void } = $props();

  let status = $state<WorkspaceStatus>(undefined);

  const workspaceId = $derived(workspace?.id);
  const summary = $derived(summarizeSessions(sessionStore.sessions));
  const certain = $derived(summary.attention.some((s) => s.attention?.strength === "hook"));
  const operations = $derived(gitStore.operations);
  const first = $derived(operations[0]);

  // Late answers for a workspace no longer in focus are discarded (D34).
  $effect(() => {
    const id = workspaceId;
    status = undefined;
    if (!id) return;
    let stopped = false;
    let version = 0;
    const load = async () => {
      const current = ++version;
      const result = await workspaceGit(id).catch(() => "error" as const);
      if (!stopped && current === version) status = result;
    };
    void load();
    const stop = watchWorkspace(id, () => void load());
    return () => {
      stopped = true;
      stop();
    };
  });

  const describe = (operation: GitOperation) => `${operation.action}… · ${operation.workspaceName}`;

  /** The longest waiting first; focusing it clears its attention, so the next click moves on. */
  function revealNext() {
    const agentId = summary.attention[0]?.agentId;
    if (agentId) onReveal(agentId);
  }

  function openOperations(event: MouseEvent) {
    const { left, top } = (event.currentTarget as HTMLElement).getBoundingClientRect();
    ui.menu = {
      x: left,
      y: top,
      items: operations.map((operation) => ({
        label: `Cancel ${describe(operation)}`,
        title: operation.path,
        disabled: gitStore.cancelling.includes(operation.id),
        action: () => void gitStore.cancel(operation.id),
      })),
    };
  }
</script>

<footer aria-label="Status bar">
  <span class="item" title="Agents with a running session. Working: busy with a turn. Idle: waiting at its prompt.">
    <span class="dot" class:running={summary.running > summary.idle} class:idle={summary.running > 0 && summary.running === summary.idle} aria-hidden="true"></span>
    {summary.running === 0 ? "No agents" : summary.running === 1 ? "1 agent" : `${summary.running} agents`} running
    {#if summary.working}· {summary.working} working{/if}
    {#if summary.idle}· {summary.idle} idle{/if}
  </span>
  {#if summary.stopping}
    <span class="item">
      <span class="dot stopping" aria-hidden="true"></span>
      {summary.stopping} stopping
    </span>
  {/if}
  {#if summary.attention.length}
    <button
      class="needs"
      class:weak={!certain}
      title={summary.attention.map((s) => `${s.title}: ${s.attention ? attentionLabel(s.attention) : ""}`).join("\n")}
      onclick={revealNext}
    >
      {summary.attention.length} {certain ? (summary.attention.length === 1 ? "needs" : "need") : "may need"} attention
    </button>
  {/if}
  <div class="activity" role="status">
    {#if operations.length > 1}
      <button onclick={openOperations}>{operations.length} Git actions running…</button>
    {:else if first}
      <span class="text" title={first.path}>{describe(first)}</span>
      <button
        aria-label="Cancel {first.action} in {first.workspaceName}"
        disabled={gitStore.cancelling.includes(first.id)}
        onclick={() => void gitStore.cancel(first.id)}
      >
        {gitStore.cancelling.includes(first.id) ? "Cancelling…" : "Cancel"}
      </button>
    {:else if gitStore.note}
      <span class="text note" title={gitStore.note}>{gitStore.note}</span>
    {/if}
  </div>
  {#if workspace}
    {@const detail = `${workspace.name} · ${workspaceDetail(status)}`}
    <span class="text workspace" title={`${detail}\n${workspace.path}`}>{detail}</span>
  {/if}
  <button class="help" title="Keyboard shortcuts (Ctrl+Shift+/)" aria-label="Keyboard shortcuts" onclick={() => ui.open({ kind: "shortcuts" })}>?</button>
</footer>

<style>
  footer {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 24px;
    padding: 0 var(--space-3);
    overflow: hidden;
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    background: var(--panel);
    border-top: 1px solid var(--border);
  }
  .item {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
  }
  .activity {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }
  .text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note {
    color: var(--ok);
  }
  .workspace {
    flex: 0 1 auto;
    max-width: 45%;
  }
  button {
    flex: none;
    height: 18px;
    padding: 0 var(--space-2);
    line-height: 1;
  }
  .help {
    width: 18px;
    padding: 0;
  }
  .needs {
    font-weight: 600;
    color: var(--bg);
    background: var(--attention);
    border-color: var(--attention);
  }
  .needs:hover:not(:disabled) {
    background: var(--attention);
    filter: brightness(1.1);
  }
  .needs.weak {
    font-weight: 400;
    color: var(--attention);
    background: none;
    border-style: dashed;
  }
</style>
