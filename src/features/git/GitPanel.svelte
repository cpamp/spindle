<script lang="ts">
  import { onMount } from "svelte";
  import { projectGit, workspaceGit, type GitStatus, type Repository } from "../../services/git";
  import type { Workspace } from "../../services/projects";
  import { errorMessage } from "../../services/sessions";
  import { ui } from "../../state/ui.svelte";
  import ChangedFiles from "./ChangedFiles.svelte";

  let { workspace }: { workspace: Workspace } = $props();
  let status = $state<GitStatus | null>(null);
  let repository = $state<Repository | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let generation = 0;
  const missing = $derived(repository?.worktrees.filter((w) => w.missing && !w.main && !w.locked) ?? []);

  async function refresh() {
    const version = ++generation;
    loading = true;
    error = null;
    const results = await Promise.allSettled([workspaceGit(workspace.id), projectGit(workspace.projectId)]);
    if (version !== generation) return;
    status = results[0].status === "fulfilled" ? results[0].value : null;
    repository = results[1].status === "fulfilled" ? results[1].value : null;
    error = results.filter((r) => r.status === "rejected").map((r) => errorMessage(r.reason)).join("; ") || null;
    loading = false;
  }
  onMount(() => {
    void refresh();
    const focus = () => void refresh();
    window.addEventListener("focus", focus);
    return () => { generation++; window.removeEventListener("focus", focus); };
  });
</script>
<section aria-label="Git status" class="git-panel">
  <header>
    <strong>Git · {workspace.name}</strong>
    <button disabled={loading} onclick={refresh}>Refresh Git</button>
    {#if workspace.kind === "worktree" && !workspace.missing}
      <button onclick={() => ui.open({ kind: "remove-worktree", workspace })}>Remove worktree…</button>
    {/if}
  </header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if status}
    <p>{status.branch ?? "Detached HEAD"}{status.head ? "" : " (no commits)"}
      {#if status.upstream} · {status.upstream} · ↑{status.ahead ?? "?"} ↓{status.behind ?? "?"}{/if}
    </p>
    {#if status.files.length}<ChangedFiles files={status.files} />{:else}<p class="hint">Working tree clean</p>{/if}
  {:else if !loading && !error}<p class="hint">Not a Git repository. Git features are disabled.</p>{/if}
  {#if missing.length}
    <p class="warning">{missing.length} externally deleted worktree(s) detected. Saved workspaces are kept.</p>
    <button onclick={() => ui.open({ kind: "prune-worktrees", projectId: workspace.projectId, paths: missing.map((w) => w.path) })}>Review stale worktrees…</button>
  {/if}
</section>
<style>
  .git-panel { flex: none; max-height: 34vh; overflow: auto; padding: 8px 12px; border-top: 1px solid var(--border); background: var(--panel); }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  strong { margin-right: auto; }
  p { margin: 5px 0; }
  .warning { color: var(--warn); }
</style>
