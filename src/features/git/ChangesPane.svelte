<script lang="ts" module>
  /** Unfinished commit messages by workspace: the rail re-creates this pane on every switch. */
  const drafts: Record<string, string> = {};
</script>

<script lang="ts">
  // Review a workspace's changes and act on them (Phase 8), inside `ReviewView`.
  import { onMount, untrack, type Snippet } from "svelte";
  import { fetch, pull, push, commit, filePatch, fileSides, stagePaths, unstagePaths, workspaceChanges, type FileChange, type FilePatch, type FileSides, type WorkspaceChanges } from "../../services/git";
  import type { Workspace } from "../../services/projects";
  import { errorMessage } from "../../services/sessions";
  import { gitStore, type ReviewControls } from "../../state/git.svelte";
  import { ui } from "../../state/ui.svelte";
  import { canStage, isStaged, pathsOf, runningMessage, stagedCount } from "./actions";
  import PatchView from "./PatchView.svelte";
  import SendToAgent from "./SendToAgent.svelte";
  import type { LineRange } from "./references";
  import { refreshWorkspace, watchWorkspace } from "./refresh";
  import { modesFor, resolveMode, WIDE_PANE, type DiffMode } from "./viewMode";

  let { workspace, focused, actions }: { workspace: Workspace; focused: boolean; actions?: Snippet } = $props();
  /** Fixed for this instance (the parent keys it): a queued commit must not follow the prop to another repo. */
  const workspaceId = untrack(() => workspace.id);

  let root: HTMLElement;
  /** `undefined` until the first answer; `null` means this isn't a Git repository. */
  let changes = $state<WorkspaceChanges | null | undefined>(undefined);
  let selected = $state<FileChange | null>(null);
  let selection = $state<LineRange | undefined>(undefined);
  let patch = $state<FilePatch | null>(null);
  let sides = $state.raw<Extract<FileSides, { kind: "available" }> | null>(null);
  /** Why Git output is showing in place of the highlighted view. */
  let fallback = $state<string | null>(null);
  let DiffView = $state.raw<typeof import("./DiffView.svelte").default | null>(null);
  let width = $state(0);
  let error = $state<string | null>(null);
  let patchError = $state<string | null>(null);
  let loading = $state(false);
  // Late answers from a superseded request are discarded (D34).
  let generation = 0;
  let patchGeneration = 0;
  let message = $state(drafts[workspaceId] ?? "");
  /** A queued commit or network action; backend state also covers staging and filters. */
  let acting = $state<string | null>(null);
  let actionError = $state<string | null>(null);
  let actionNote = $state<string | null>(null);
  let confirming = $state<{ agents: string[] } | null>(null);
  // One at a time, in the order clicked: the backend refuses a second Git action in a work tree.
  let queue: Promise<unknown> = Promise.resolve();
  let queued = 0;
  let closed = false;

  const mode = $derived(resolveMode(ui.diffMode, width));
  const highlighted = $derived(mode !== "git");
  const files = $derived(changes?.files ?? []);
  const position = $derived.by(() => {
    if (!changes) return workspace.name;
    const unborn = changes.head ? "" : " · no commits";
    return `${workspace.name} · ${changes.branch ?? "Detached HEAD"}${unborn}`;
  });
  const added = $derived(files.reduce((sum, f) => sum + (f.added ?? 0), 0));
  const deleted = $derived(files.reduce((sum, f) => sum + (f.deleted ?? 0), 0));
  const operation = $derived(gitStore.operations.find((op) => op.workspaceId === workspaceId || op.path === changes?.repoRoot));
  const busy = $derived(!!acting || !!operation);
  const commitBlocked = $derived(busy || !message.trim() || !!changes?.conflicts);

  async function refresh() {
    const version = ++generation;
    loading = true;
    try {
      const result = await workspaceChanges(workspaceId);
      // Read before a queued action finished, it would undo a box just clicked. One follows it.
      if (version !== generation || queued > 0) return;
      error = null;
      changes = result;
      const list = result?.files ?? [];
      const current = list.find((f) => f.path === selected?.path) ?? list[0] ?? null;
      if (current?.path !== selected?.path) clearFile();
      selected = current;
      await loadFile(current);
    } catch (e) {
      if (version === generation) error = errorMessage(e);
    } finally {
      if (version === generation) loading = false;
    }
  }

  function clearFile() {
    selection = undefined;
    patch = null;
    sides = null;
    fallback = null;
  }

  async function loadFile(file: FileChange | null) {
    const version = ++patchGeneration;
    patchError = null;
    if (!file) {
      clearFile();
      return;
    }
    if (!highlighted) return showPatch(file, version, null);
    const result = await readSides(file);
    if (version !== patchGeneration) return;
    if (result.kind === "unavailable") return showPatch(file, version, result.reason);
    // The same text keeps the same view, so a refresh doesn't lose the scroll position.
    if (result.base !== sides?.base || result.current !== sides?.current) sides = result;
    patch = null;
    fallback = null;
  }

  async function readSides(file: FileChange): Promise<FileSides> {
    try {
      const [component, result] = await Promise.all([import("./DiffView.svelte"), fileSides(workspaceId, file.path, file.originalPath)]);
      DiffView = component.default;
      return result;
    } catch (e) {
      return { kind: "unavailable", reason: `The highlighted view couldn't load: ${errorMessage(e)}.` };
    }
  }

  async function showPatch(file: FileChange, version: number, reason: string | null) {
    selection = undefined;
    sides = null;
    fallback = reason;
    try {
      const result = await filePatch(workspaceId, file.path, file.originalPath);
      if (version === patchGeneration) patch = result;
    } catch (e) {
      if (version === patchGeneration) {
        patch = null;
        patchError = errorMessage(e);
      }
    }
  }

  function diffViewFailed(message: string) {
    if (selected) void showPatch(selected, ++patchGeneration, `The highlighted view couldn't load: ${message}.`);
  }

  function select(file: FileChange) {
    if (file.path === selected?.path) return;
    selected = file;
    clearFile();
    void loadFile(file);
  }

  /** Refreshes when the last queued action is done, and after a failure shows what Git left. */
  function act<T>(action: () => Promise<T>): Promise<T | undefined> {
    queued++;
    const result = queue.then(action).then(
      (value) => value,
      (e: unknown) => {
        // Closing the pane mustn't lose the reason a commit failed.
        if (closed) ui.error = errorMessage(e);
        actionError = errorMessage(e);
        return undefined;
      },
    );
    queue = result.then(() => {
      if (--queued === 0) refreshWorkspace(workspaceId);
    });
    return result;
  }

  function toggleStaged(file: FileChange) {
    actionError = actionNote = null;
    const staging = !isStaged(file);
    // Drawn at once. The refresh afterwards puts it right if Git disagreed.
    file.staged = staging ? "all" : "none";
    const paths = pathsOf(file);
    void act(() => (staging ? stagePaths : unstagePaths)(workspaceId, paths));
  }

  async function longAction<T>(label: string, action: () => Promise<T>): Promise<T | undefined> {
    actionError = actionNote = null;
    confirming = null;
    acting = label;
    try {
      return await act(action);
    } finally {
      acting = null;
    }
  }

  async function submitCommit() {
    const text = message;
    const summary = await longAction("Committing…", () => commit(workspaceId, text));
    if (summary === undefined) return;
    if (message === text) message = "";
    actionNote = summary || "Committed.";
  }

  async function networkAction(action: "fetch" | "pull" | "push", confirmRunning = false) {
    const labels = { fetch: "Fetching…", pull: "Pulling…", push: "Pushing…" };
    const result = await longAction(labels[action], async () => {
      if (action === "pull") return pull(workspaceId, confirmRunning);
      await (action === "fetch" ? fetch : push)(workspaceId);
      return { kind: "done" as const };
    });
    if (result?.kind === "agentsRunning") confirming = { agents: result.agents };
    if (result?.kind === "done") actionNote = { fetch: "Fetched.", pull: "Pulled.", push: "Pushed." }[action];
  }

  function commitKey(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && !commitBlocked) {
      event.preventDefault();
      void submitCommit();
    }
  }

  const MODE_NAMES: Record<DiffMode, string> = { git: "Git output", unified: "Unified", split: "Split" };

  const STATUS_NAMES: Record<string, string> = {
    A: "Added",
    C: "Copied",
    D: "Deleted",
    M: "Modified",
    R: "Renamed",
    T: "Type changed",
    U: "Conflict",
    "?": "Untracked",
  };

  // Git output and the highlighted view read different things. Unified and Split read the same.
  $effect(() => {
    void highlighted;
    untrack(() => {
      if (changes) void loadFile(selected);
    });
  });

  // A success is old news soon, unlike a failure, which stays until dismissed.
  $effect(() => {
    if (!actionNote) return;
    const timer = setTimeout(() => (actionNote = null), 8000);
    return () => clearTimeout(timer);
  });

  // Keyboard input follows the focused pane, as it does for terminals.
  $effect(() => {
    if (focused && !root.contains(document.activeElement)) root.focus({ preventScroll: true });
  });

  onMount(() => {
    void refresh();
    const stop = watchWorkspace(workspaceId, () => void refresh());
    const controls: ReviewControls = {
      workspaceId,
      get busy() { return busy; },
      get changes() { return changes; },
      run: (action) => void networkAction(action),
    };
    gitStore.reviewControls = controls;
    return () => {
      if (gitStore.reviewControls === controls) gitStore.reviewControls = null;
      drafts[workspaceId] = message;
      closed = true;
      generation++;
      patchGeneration++;
      stop();
    };
  });
</script>

<section class="changes" aria-label="Changes in {workspace.name}" tabindex="-1" bind:this={root} bind:clientWidth={width}>
  <header>
    <strong>Changes</strong>
    <span class="meta" title={workspace.path}>{position}</span>
    <span class="actions">
      <span class="switch" role="group" aria-label="View">
        {#each modesFor(width) as option (option)}
          <button class:active={mode === option} aria-pressed={mode === option} disabled={!changes} onclick={() => ui.setDiffMode(option)}>{MODE_NAMES[option]}</button>
        {/each}
      </span>
      <button disabled={loading} onclick={() => refreshWorkspace(workspaceId)}>Refresh</button>
      {@render actions?.()}
    </span>
  </header>
  {#if error}<p class="message error" role="alert">{error}</p>{/if}
  {#if acting || operation}
    <div class="message" role="status">
      {acting ?? `${operation?.action}…`}
      {#if operation}
        <button disabled={gitStore.cancelling.includes(operation.id)} onclick={() => { if (operation) void gitStore.cancel(operation.id); }}>
          {gitStore.cancelling.includes(operation.id) ? "Cancelling…" : "Cancel Git action"}
        </button>
      {/if}
    </div>
  {/if}
  {#if actionNote}<p class="message note" role="status">{actionNote}</p>{/if}
  {#if actionError}
    <div class="message error action-error" role="alert">
      <code>{actionError}</code>
      <button onclick={() => (actionError = null)}>Dismiss</button>
    </div>
  {/if}
  {#if confirming}
    <div class="message confirm" role="alert">
      <span>{runningMessage(confirming.agents, "Pulling")}</span>
      <button class="danger" onclick={() => void networkAction("pull", true)}>Pull anyway</button>
      <button onclick={() => (confirming = null)}>Cancel</button>
    </div>
  {/if}
  {#if changes === null}
    <div class="empty"><p>Not a Git repository.</p></div>
  {:else if changes && files.length === 0}
    <div class="empty">
      <p>No uncommitted changes.</p>
    </div>
  {:else if changes}
    <div class="review">
      <div class="file-list">
        <p class="summary">
          {changes.totalFiles} {changes.totalFiles === 1 ? "file" : "files"}
          <span class="added">+{added}</span> <span class="deleted">−{deleted}</span>
        </p>
        {#if changes.totalFiles > files.length}
          <p class="message warn">Showing the first {files.length.toLocaleString()}. Use a terminal to see the rest.</p>
        {/if}
        <ul aria-label="Changed files">
          {#each files as file (file.path)}
            <li class:selected={file.path === selected?.path}>
              {#if file.staged}
                <input
                  type="checkbox"
                  aria-label="Staged: {file.path}"
                  title={canStage(file) ? (isStaged(file) ? "Unstage" : "Stage") : "Resolve this conflict in an agent or terminal"}
                  checked={isStaged(file)}
                  indeterminate={file.staged === "some"}
                  disabled={!canStage(file) || busy}
                  onchange={() => toggleStaged(file)}
                />
              {/if}
              <button class="file" class:selected={file.path === selected?.path} aria-current={file.path === selected?.path} onclick={() => select(file)}>
                <code class="status s-{file.status === '?' ? 'untracked' : file.status}" title={STATUS_NAMES[file.status] ?? file.status}>{file.status}</code>
                <span class="path">{file.originalPath ? `${file.originalPath} → ` : ""}{file.path}</span>
                <span class="counts">
                  {#if file.binary}binary{:else if file.added !== null}<span class="added">+{file.added}</span> <span class="deleted">−{file.deleted}</span>{/if}
                </span>
              </button>
            </li>
          {/each}
        </ul>
        <form class="commit" onsubmit={(event) => { event.preventDefault(); void submitCommit(); }}>
          <textarea rows="2" aria-label="Commit message" placeholder="Commit message" bind:value={message} onkeydown={commitKey}></textarea>
          {#if changes.conflicts}
            <p class="hint">Resolve the conflicts in an agent or terminal, then commit.</p>
          {/if}
          <div class="commit-row">
            <span class="hint">{stagedCount(changes.stagedFiles)}</span>
            <button type="submit" disabled={commitBlocked} title="Ctrl+Enter">Commit</button>
          </div>
        </form>
      </div>
      <div class="diff">
        {#if selected}
          <div class="send-file">
            <span class="hint">{selection ? `Lines ${selection.start}–${selection.end}` : selected.path}</span>
            <SendToAgent {workspaceId} repoRoot={changes.repoRoot} reference={{ path: selected.path, lines: selection }} label={selection ? "Send selection" : "Send file"} />
          </div>
        {/if}
        {#if fallback}
          <p class="message fallback">{fallback} Showing Git output.</p>
        {/if}
        {#if patch?.truncated}
          <p class="message warn">Only the first 1 MiB is shown. Use a terminal to see the rest.</p>
        {/if}
        {#if patchError}
          <p class="message error" role="alert">{patchError}</p>
        {:else if sides && DiffView}
          <div class="patch-host">
            {#key selected?.path}
              <DiffView path={selected?.path ?? ""} base={sides.base} current={sides.current} hunks={sides.hunks} split={mode === "split"} wrap={width < WIDE_PANE} onFail={diffViewFailed} onSelection={(lines) => (selection = lines)} />
            {/key}
          </div>
        {:else if patch && patch.patch}
          <div class="patch-host">
            {#key selected?.path}<PatchView patch={patch.patch} path={selected?.path ?? ""} {workspaceId} repoRoot={changes.repoRoot} />{/key}
          </div>
        {:else if patch}
          <div class="empty"><p>Git has no text to show for this file.</p></div>
        {:else}
          <div class="empty"><p>Loading…</p></div>
        {/if}
      </div>
    </div>
  {:else if !error}
    <div class="empty"><p>Loading…</p></div>
  {/if}
</section>

<style>
  .changes {
    /* Named: PatchView's wrapping follows this pane's width, not the device's. */
    container: changes / inline-size;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .changes:focus {
    outline: none;
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-2);
    min-height: 30px;
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-3);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  header button {
    flex: none;
    padding: 1px var(--space-3);
  }
  strong {
    font-weight: 600;
    white-space: nowrap;
  }
  .meta {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-left: auto;
  }
  .switch {
    display: flex;
  }
  .switch button:not(:first-child) {
    margin-left: -1px;
  }
  .switch button:first-child {
    border-radius: 4px 0 0 4px;
  }
  .switch button:last-child {
    border-radius: 0 4px 4px 0;
  }
  .switch button:not(:first-child, :last-child) {
    border-radius: 0;
  }
  .switch button.active {
    color: var(--accent);
    background: var(--selected);
  }
  .message {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: 12px;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .warn {
    color: var(--warn);
  }
  .fallback {
    color: var(--muted);
  }
  .note {
    color: var(--ok);
    overflow-wrap: anywhere;
  }
  .action-error {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    max-height: 30%;
    overflow: auto;
  }
  .action-error code {
    flex: 1;
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .action-error button {
    position: sticky;
    top: 0;
    flex: none;
    padding: 1px var(--space-3);
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    color: var(--warn);
  }
  .confirm span {
    flex: 1 1 200px;
  }
  .confirm button {
    padding: 1px var(--space-3);
  }
  .empty {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
    padding: var(--space-4);
    color: var(--muted);
    text-align: center;
  }
  .empty p {
    margin: 0;
  }
  /* Narrow pane: the list above the patch. Wide pane: side by side. */
  .review {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .file-list {
    display: flex;
    flex: none;
    flex-direction: column;
    max-height: 50%;
    min-width: 0;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .diff {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .patch-host {
    flex: 1;
    min-height: 0;
  }
  .send-file {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }
  .send-file span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @container changes (min-width: 600px) {
    .review {
      flex-direction: row;
    }
    .file-list {
      flex: 0 0 min(280px, 40%);
      max-height: none;
      border-right: 1px solid var(--border);
      border-bottom: 0;
    }
  }
  .summary {
    flex: none;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: 11px;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
  }
  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
  }
  li.selected {
    background: var(--selected);
  }
  li input {
    flex: none;
    width: auto;
    margin: 4px 0 0 var(--space-3);
  }
  .file {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 0 var(--space-2);
    min-width: 0;
    padding: 2px var(--space-3) 2px var(--space-2);
    font-size: 12px;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 0;
  }
  .file.selected,
  .file.selected:hover:not(:disabled) {
    background: none;
  }
  .status {
    flex: none;
    min-width: 1ch;
    color: var(--warn);
  }
  .s-A,
  .s-untracked {
    color: var(--ok);
  }
  .s-D,
  .s-U {
    color: var(--danger);
  }
  .path {
    flex: 1 1 60%;
    min-width: 0;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .counts {
    flex: none;
    margin-left: auto;
    font-size: 11px;
    color: var(--muted);
  }
  .added {
    color: var(--ok);
  }
  .deleted {
    color: var(--danger);
  }
  .commit {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-top: 1px solid var(--border);
  }
  .commit textarea {
    width: 100%;
    min-height: 44px;
    padding: var(--space-1) var(--space-2);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  .commit-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }
  .commit-row button {
    padding: 1px var(--space-3);
  }
</style>
