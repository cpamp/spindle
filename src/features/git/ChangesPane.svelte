<script lang="ts" module>
  import type { Side } from "../../services/git";

  /** Unfinished commit messages by workspace: the rail re-creates this pane on every switch. */
  const drafts: Record<string, string> = {};

  /** An unsaved edit: the editor's text (`\n` line breaks), and the disk copy it started from. */
  interface Edit {
    text: string;
    hash: string | null;
    ending: "\n" | "\r\n";
  }
  /** Unsaved edits by workspace and path. Like commit messages, they outlive the pane. */
  const savedEdits: Record<string, Record<string, Edit>> = {};
  const savedCollapsed: Record<string, Record<Side, boolean>> = {};
</script>

<script lang="ts">
  // Review a workspace's changes and act on them (Phase 8), inside `ReviewView`. Two lists, staged
  // and unstaged, each with its own diff. Staging goes through `StagingModel`, so the lists change
  // the moment something is clicked and nothing waits for Git.
  import { onMount, untrack, type Snippet } from "svelte";
  import { FILE_CHANGED, pull, push, commit, filePatch, fileSides, workspaceChanges, writeFile, type FileChange, type FilePatch, type FileSides, type Hunk } from "../../services/git";
  import type { Workspace } from "../../services/projects";
  import { errorMessage } from "../../services/sessions";
  import { gitStore, type ReviewControls } from "../../state/git.svelte";
  import { ui } from "../../state/ui.svelte";
  import { canStage, runningMessage, stagedCount } from "./actions";
  import FileSection from "./FileSection.svelte";
  import { coversAll, lineEnding, stagedText, unstagedText, withEnding, type Picked } from "./lineStaging";
  import PatchView from "./PatchView.svelte";
  import SendToAgent from "./SendToAgent.svelte";
  import type { LineRange } from "./references";
  import { refreshWorkspace, watchWorkspace } from "./refresh";
  import { StagingModel } from "./stagingModel.svelte";
  import UnsavedDialog from "./UnsavedDialog.svelte";
  import { modesFor, resolveMode, WIDE_PANE, type DiffMode } from "./viewMode";

  let { workspace, focused, actions }: { workspace: Workspace; focused: boolean; actions?: Snippet } = $props();
  /** Fixed for this instance (the parent keys it): a queued commit must not follow the prop to another repo. */
  const workspaceId = untrack(() => workspace.id);

  /** The highlighted view's two sides, for the selected file on one side. */
  interface Sides {
    side: Side;
    path: string;
    base: string;
    current: string;
    /** Git's; null after a change made here, until the text next changes. */
    hunks: Hunk[] | null;
    baseHash: string | null;
    currentHash: string | null;
    /** The index copy's hash, or the pending answer of the last line change made here. */
    indexHash: string | null | Promise<string | undefined>;
  }

  let root: HTMLElement;
  let selected = $state<{ side: Side; path: string } | null>(null);
  let selection = $state<LineRange | undefined>(undefined);
  let picked = $state.raw<Picked | null>(null);
  let patch = $state<FilePatch | null>(null);
  let sides = $state.raw<Sides | null>(null);
  /** Changed to rebuild the diff, as after throwing away an edit. */
  let viewVersion = $state(0);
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
  let edits = $state.raw<Record<string, Edit>>(savedEdits[workspaceId] ?? {});
  /** A save refused because something else wrote the file meanwhile. */
  let saveConflict = $state<string | null>(null);
  let asking = $state<{ paths: string[]; lines: boolean; then: (save: boolean) => Promise<void> } | null>(null);
  let collapsed = $state<Record<Side, boolean>>(savedCollapsed[workspaceId] ?? { staged: false, unstaged: false });
  /** A queued commit or network action; staging never sets this. */
  let acting = $state(false);
  let actionError = $state<string | null>(null);
  let confirming = $state<{ agents: string[] } | null>(null);
  // One at a time, in the order clicked: the backend refuses a second commit or network action here.
  let queue: Promise<unknown> = Promise.resolve();
  let queued = 0;
  let closed = false;

  const model = new StagingModel(workspaceId, {
    failed: (reason) => {
      actionError = reason;
    },
    settled: () => {
      if (!closed) void refresh();
    },
  });

  const changes = $derived(model.snapshot);
  const lists = $derived(model.lists);
  const mode = $derived(resolveMode(ui.diffMode, width));
  const highlighted = $derived(mode !== "git");
  const selectedFile = $derived(selected ? (lists[selected.side].find((f) => f.path === selected!.path) ?? null) : null);
  const unsaved = $derived(new Set(Object.keys(edits)));
  const edit = $derived(selected?.side === "unstaged" ? (edits[selected.path] ?? null) : null);
  const editable = $derived(!!sides && sides.side === "unstaged" && sides.currentHash !== null && lineEnding(sides.current) !== "mixed");
  /** The file changed on disk after editing started; saving would overwrite that. */
  const diskChanged = $derived(!!edit && !!sides && sides.path === selected?.path && sides.currentHash !== edit.hash);
  const position = $derived.by(() => {
    if (!changes) return workspace.name;
    const unborn = changes.head ? "" : " · no commits";
    return `${workspace.name} · ${changes.branch ?? "Detached HEAD"}${unborn}`;
  });
  const stagedTotal = $derived(lists.staged.length + Math.max(0, (changes?.totalStaged ?? 0) - (changes?.staged.length ?? 0)));
  const operation = $derived(gitStore.operations.find((op) => op.workspaceId === workspaceId || op.path === changes?.repoRoot));
  const busy = $derived(acting || !!operation);
  const commitBlocked = $derived(busy || !message.trim() || !!changes?.conflicts || stagedTotal === 0);
  const lineVerb = $derived(selected?.side === "staged" ? "Unstage" : "Stage");

  async function refresh() {
    const version = ++generation;
    const seen = model.mark();
    loading = true;
    try {
      const result = await workspaceChanges(workspaceId);
      if (version !== generation || closed) return;
      error = null;
      model.accept(result, seen);
      const moved = keepSelection();
      // A change made here is drawn already; Git's copy of it comes with the read after the queue
      // empties. A newly selected file has nothing drawn yet, so it loads now.
      if (moved || !model.pending) await loadFile();
    } catch (e) {
      if (version === generation) error = errorMessage(e);
    } finally {
      if (version === generation) loading = false;
    }
  }

  /** Keeps the selected file, on the other side if it moved, or picks the first. True if it changed. */
  function keepSelection(): boolean {
    if (selectedFile) return false;
    const path = selected?.path;
    const other: Side = selected?.side === "staged" ? "unstaged" : "staged";
    const moved = path === undefined ? undefined : lists[other].find((f) => f.path === path);
    const next: { side: Side; path: string } | null = moved ? { side: other, path: moved.path } : lists.unstaged[0] ? { side: "unstaged" as const, path: lists.unstaged[0].path } : lists.staged[0] ? { side: "staged" as const, path: lists.staged[0].path } : null;
    if (next?.side === selected?.side && next?.path === selected?.path) return false;
    selected = next;
    clearFile();
    return true;
  }

  function clearFile() {
    selection = undefined;
    picked = null;
    patch = null;
    sides = null;
    fallback = null;
  }

  async function loadFile() {
    const version = ++patchGeneration;
    patchError = null;
    const file = selectedFile;
    const side = selected?.side;
    if (!file || !side) {
      clearFile();
      return;
    }
    if (!highlighted) return showPatch(file, side, version, null);
    const result = await readSides(file, side);
    if (version !== patchGeneration) return;
    if (result.kind === "unavailable") return showPatch(file, side, version, result.reason);
    const indexHash = side === "unstaged" ? result.baseHash : result.currentHash;
    // The same text keeps the same view, so a refresh doesn't lose the scroll position.
    if (sides && sides.side === side && sides.path === file.path && result.base === sides.base && result.current === sides.current) {
      sides = { ...sides, baseHash: result.baseHash, currentHash: result.currentHash, indexHash };
    } else {
      sides = { side, path: file.path, base: result.base, current: result.current, hunks: result.hunks, baseHash: result.baseHash, currentHash: result.currentHash, indexHash };
    }
    patch = null;
    fallback = null;
  }

  async function readSides(file: FileChange, side: Side): Promise<FileSides> {
    try {
      const [component, result] = await Promise.all([import("./DiffView.svelte"), fileSides(workspaceId, file.path, file.originalPath, side)]);
      DiffView = component.default;
      return result;
    } catch (e) {
      return { kind: "unavailable", reason: `The highlighted view couldn't load: ${errorMessage(e)}.` };
    }
  }

  async function showPatch(file: FileChange, side: Side, version: number, reason: string | null) {
    selection = undefined;
    picked = null;
    sides = null;
    fallback = reason;
    try {
      const result = await filePatch(workspaceId, file.path, file.originalPath, side);
      if (version === patchGeneration) patch = result;
    } catch (e) {
      if (version === patchGeneration) {
        patch = null;
        patchError = errorMessage(e);
      }
    }
  }

  function diffViewFailed(reason: string) {
    if (selectedFile && selected) void showPatch(selectedFile, selected.side, ++patchGeneration, `The highlighted view couldn't load: ${reason}.`);
  }

  function select(file: FileChange, side: Side) {
    if (file.path === selected?.path && side === selected.side) return;
    selected = { side, path: file.path };
    clearFile();
    void loadFile();
  }

  // --- Staging. Never waits for Git; `StagingModel` queues the work.

  function startAction() {
    actionError = null;
    gitStore.clearNote();
  }

  /** Asks about unsaved edits first, unless there are none. */
  function withSaved(paths: string[], lines: boolean, then: (save: boolean) => Promise<void> | void) {
    const dirty = paths.filter((path) => edits[path]);
    if (!dirty.length) return void then(false);
    asking = { paths: dirty, lines, then: async (save) => then(save) };
  }

  async function answer(save: boolean) {
    const question = asking;
    asking = null;
    if (!question) return;
    if (save) {
      for (const path of question.paths) if ((await saveEdit(path)) === undefined) return;
    } else {
      for (const path of question.paths) discardEdit(path);
    }
    await question.then(save);
  }

  function toggle(file: FileChange, side: Side) {
    if (!canStage(file)) return;
    startAction();
    if (side === "staged") return moveFile(file, side, () => model.unstage(file));
    withSaved([file.path], false, () => moveFile(file, side, () => model.stage(file)));
  }

  /** Moves the selection to the next row when the selected file leaves its list. */
  function moveFile(file: FileChange, side: Side, run: () => void) {
    const wasSelected = selected?.side === side && selected.path === file.path;
    const index = lists[side].findIndex((f) => f.path === file.path);
    run();
    if (!wasSelected) return;
    const next = lists[side][Math.min(index, lists[side].length - 1)];
    if (next && next.path !== file.path) select(next, side);
    else if (keepSelection()) void loadFile();
  }

  function bulk(side: Side) {
    startAction();
    if (side === "staged") {
      model.unstageAll();
      if (keepSelection()) void loadFile();
      return;
    }
    const listed = Object.keys(edits).filter((path) => lists.unstaged.some((f) => f.path === path));
    withSaved(listed, false, () => {
      model.stageAll();
      if (keepSelection()) void loadFile();
    });
  }

  function stageLines(target: Picked) {
    if (!sides || !selected) return;
    startAction();
    if (selected.side === "unstaged" && edit) {
      const path = selected.path;
      asking = {
        paths: [path],
        lines: true,
        // Saved by `answer` first: the lines were picked in the edited text, which is on disk now.
        then: async (save) => {
          if (save && sides?.path === path) applyLines(target);
        },
      };
      return;
    }
    applyLines(target);
  }

  function applyLines({ pick, hunks }: Picked) {
    const shown = sides;
    const file = selectedFile;
    const side = selected?.side;
    if (!shown || !file || !side) return;
    if (coversAll(hunks, pick)) return toggle(file, side);
    let text: string;
    try {
      text = side === "unstaged" ? stagedText(shown.base, shown.current, hunks, pick) : unstagedText(shown.base, shown.current, hunks, pick);
    } catch (e) {
      actionError = errorMessage(e);
      return;
    }
    const hash = model.setText(file, side === "unstaged" ? "stage" : "unstage", text, shown.indexHash);
    // Drawn at once: unstaged now compares against the new index copy; staged now shows it.
    sides = side === "unstaged" ? { ...shown, base: text, hunks: null, indexHash: hash } : { ...shown, current: text, hunks: null, indexHash: hash };
    picked = null;
  }

  // --- Editing the unstaged side.

  function draftChanged(text: string | null) {
    const shown = sides;
    if (!shown || shown.side !== "unstaged") return;
    const { path } = shown;
    if (text === null) {
      if (edits[path]) discardEdit(path, false);
      return;
    }
    const ending = lineEnding(shown.current);
    if (ending === "mixed") return;
    edits = { ...edits, [path]: { text, hash: edits[path]?.hash ?? shown.currentHash, ending } };
  }

  function discardEdit(path: string, rebuild = true) {
    if (!edits[path]) return;
    const rest = { ...edits };
    delete rest[path];
    edits = rest;
    if (path === saveConflict) saveConflict = null;
    if (rebuild && sides?.path === path && sides.side === "unstaged") viewVersion++;
  }

  /** Resolves to the text now on disk, or undefined if it wasn't saved. */
  async function saveEdit(path: string, overwrite = false): Promise<string | undefined> {
    const pending = edits[path];
    if (!pending) return sides?.path === path ? sides.current : undefined;
    const text = withEnding(pending.text, pending.ending);
    try {
      const hash = await writeFile(workspaceId, path, text, overwrite ? null : pending.hash);
      // Edited again while saving: keep the newer edit, now based on what was saved.
      if (edits[path] === pending) discardEdit(path, false);
      else if (edits[path]) edits = { ...edits, [path]: { ...edits[path]!, hash } };
      if (sides?.side === "unstaged" && sides.path === path) sides = { ...sides, current: text, currentHash: hash, hunks: null };
      if (saveConflict === path) saveConflict = null;
      refreshWorkspace(workspaceId);
      return text;
    } catch (e) {
      const reason = errorMessage(e);
      if (reason.includes(FILE_CHANGED)) saveConflict = path;
      else actionError = reason;
      return undefined;
    }
  }

  function saveSelected() {
    if (selected?.side === "unstaged" && edits[selected.path]) void saveEdit(selected.path);
  }

  // --- Commit and network actions, in their own queue after any staging still on its way.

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

  async function longAction<T>(action: () => Promise<T>): Promise<T | undefined> {
    startAction();
    confirming = null;
    acting = true;
    try {
      return await act(async () => {
        await model.idle();
        return action();
      });
    } finally {
      acting = false;
    }
  }

  async function submitCommit() {
    const text = message;
    const summary = await longAction(() => commit(workspaceId, text));
    if (summary === undefined) return;
    if (message === text) message = "";
    gitStore.showNote(`${workspace.name}: ${summary || "Committed."}`);
  }

  async function networkAction(action: "pull" | "push", confirmRunning = false) {
    const result = await longAction(async () => {
      if (action === "pull") return pull(workspaceId, confirmRunning);
      await push(workspaceId);
      return { kind: "done" as const };
    });
    if (result?.kind === "agentsRunning") confirming = { agents: result.agents };
    if (result?.kind === "done") gitStore.showNote(`${workspace.name}: ${{ pull: "Pulled.", push: "Pushed." }[action]}`);
  }

  function commitKey(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && !commitBlocked) {
      event.preventDefault();
      void submitCommit();
    }
  }

  /** Arrows move through both lists, as shown; Space stages or unstages the row. */
  function rowKey(event: KeyboardEvent, file: FileChange, side: Side) {
    const order = [
      ...(collapsed.staged ? [] : lists.staged.map((f) => ({ side: "staged" as const, file: f }))),
      ...(collapsed.unstaged ? [] : lists.unstaged.map((f) => ({ side: "unstaged" as const, file: f }))),
    ];
    const at = order.findIndex((row) => row.side === side && row.file.path === file.path);
    const focusRow = (row: { side: Side; file: FileChange } | undefined) => {
      if (!row) return;
      select(row.file, row.side);
      root.querySelector<HTMLElement>(`button.file[data-side="${row.side}"][data-path="${CSS.escape(row.file.path)}"]`)?.focus();
    };
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      focusRow(order[at + (event.key === "ArrowDown" ? 1 : -1)]);
    } else if (event.key === " ") {
      event.preventDefault();
      const next = order[at + 1]?.side === side ? order[at + 1] : order[at - 1]?.side === side ? order[at - 1] : undefined;
      toggle(file, side);
      if (next) requestAnimationFrame(() => focusRow(next));
    }
  }

  function toggleSection(side: Side) {
    collapsed = { ...collapsed, [side]: !collapsed[side] };
  }

  const MODE_NAMES: Record<DiffMode, string> = { git: "Git output", unified: "Unified", split: "Split" };

  // Git output and the highlighted view read different things. Unified and Split read the same.
  $effect(() => {
    void highlighted;
    untrack(() => {
      if (changes) void loadFile();
    });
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
      savedEdits[workspaceId] = edits;
      savedCollapsed[workspaceId] = collapsed;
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
  {:else if changes && lists.staged.length === 0 && lists.unstaged.length === 0}
    <div class="empty">
      <p>No uncommitted changes.</p>
    </div>
  {:else if changes}
    <div class="review">
      <div class="file-list">
        <div class="lists">
          {#if lists.staged.length}
            <FileSection
              side="staged"
              title="Staged"
              files={lists.staged}
              total={stagedTotal}
              selected={selected?.side === "staged" ? selected.path : null}
              {unsaved}
              collapsed={collapsed.staged}
              onToggle={() => toggleSection("staged")}
              onSelect={(file) => select(file, "staged")}
              onAction={(file) => toggle(file, "staged")}
              onBulk={() => bulk("staged")}
              onKey={(event, file) => rowKey(event, file, "staged")}
            />
          {/if}
          {#if lists.unstaged.length}
            <FileSection
              side="unstaged"
              title="Changes"
              files={lists.unstaged}
              total={lists.unstaged.length + Math.max(0, changes.totalUnstaged - changes.unstaged.length)}
              selected={selected?.side === "unstaged" ? selected.path : null}
              {unsaved}
              collapsed={collapsed.unstaged}
              onToggle={() => toggleSection("unstaged")}
              onSelect={(file) => select(file, "unstaged")}
              onAction={(file) => toggle(file, "unstaged")}
              onBulk={() => bulk("unstaged")}
              onKey={(event, file) => rowKey(event, file, "unstaged")}
            />
          {/if}
        </div>
        <form class="commit" onsubmit={(event) => { event.preventDefault(); void submitCommit(); }}>
          <textarea rows="2" aria-label="Commit message" placeholder="Commit message" bind:value={message} onkeydown={commitKey}></textarea>
          {#if changes.conflicts}
            <p class="hint">Resolve the conflicts in an agent or terminal, then commit.</p>
          {/if}
          <div class="commit-row">
            <span class="hint">{stagedCount(stagedTotal)}</span>
            <button type="submit" disabled={commitBlocked} title="Ctrl+Enter">Commit</button>
          </div>
        </form>
      </div>
      <div class="diff">
        {#if selected && selectedFile}
          <div class="send-file">
            <span class="hint">
              {selected.side === "staged" ? "Staged" : "Unstaged"} ·
              {selection ? `Lines ${selection.start}–${selection.end}` : selected.path}
            </span>
            {#if edit}
              <button class="primary" title="Ctrl+S" onclick={saveSelected}>Save</button>
              <button onclick={() => discardEdit(selected!.path)}>Revert</button>
            {/if}
            {#if picked && canStage(selectedFile)}
              <button onclick={() => picked && stageLines(picked)}>{lineVerb} selected lines</button>
            {/if}
            <SendToAgent {workspaceId} repoRoot={changes.repoRoot} reference={{ path: selected.path, lines: selection }} label={selection ? "Send selection" : "Send file"} />
          </div>
        {/if}
        {#if diskChanged || saveConflict === selected?.path}
          <div class="message confirm" role="alert">
            <span>This file changed on disk since you started editing it.</span>
            <button class="danger" onclick={() => selected && void saveEdit(selected.path, true)}>Overwrite with my edits</button>
            <button onclick={() => selected && discardEdit(selected.path)}>Discard my edits</button>
          </div>
        {/if}
        {#if sides && sides.side === "unstaged" && lineEnding(sides.current) === "mixed"}
          <p class="message fallback">This file mixes line endings, so it can't be edited here.</p>
        {/if}
        {#if fallback}
          <p class="message fallback">{fallback} Showing Git output.</p>
        {/if}
        {#if patch?.truncated}
          <p class="message warn">Only the first 1 MiB is shown. Use a terminal to see the rest.</p>
        {/if}
        {#if patchError}
          <p class="message error" role="alert">{patchError}</p>
        {:else if sides && DiffView && selected}
          <div class="patch-host">
            {#key `${selected.side}\n${selected.path}\n${viewVersion}`}
              <DiffView
                path={selected.path}
                base={sides.base}
                current={sides.current}
                hunks={sides.hunks}
                split={mode === "split"}
                wrap={width < WIDE_PANE}
                {editable}
                draft={edit?.text ?? null}
                action={selectedFile && canStage(selectedFile) ? lineVerb : null}
                onFail={diffViewFailed}
                onSelection={(lines) => (selection = lines)}
                onPick={(target) => (picked = target)}
                onHunk={stageLines}
                onDraft={draftChanged}
                onSave={saveSelected}
              />
            {/key}
          </div>
        {:else if patch && patch.patch && selected}
          <div class="patch-host">
            {#key `${selected.side}\n${selected.path}`}<PatchView patch={patch.patch} path={selected.path} {workspaceId} repoRoot={changes.repoRoot} />{/key}
          </div>
        {:else if patch}
          <div class="empty"><p>Git has no text to show for this file.</p></div>
        {:else if selected}
          <div class="empty"><p>Loading…</p></div>
        {:else}
          <div class="empty"><p>Select a file.</p></div>
        {/if}
      </div>
    </div>
  {:else if !error}
    <div class="empty"><p>Loading…</p></div>
  {/if}
  {#if asking}
    <UnsavedDialog paths={asking.paths} lines={asking.lines} onSave={() => void answer(true)} onDiscard={() => void answer(false)} onCancel={() => (asking = null)} />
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
  .send-file button {
    flex: none;
    padding: 1px var(--space-3);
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
  .lists {
    flex: 1;
    min-height: 0;
    overflow: auto;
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
