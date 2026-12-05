<script lang="ts">
  // One of the Changes pane's two lists, Staged or Changes. Its row button and its bulk button are
  // never disabled while Git works: the pane's staging model takes every click (`StagingModel`).
  import type { FileChange, Side } from "../../services/git";
  import { canStage } from "./actions";

  let { side, title, files, total, selected, unsaved, collapsed, onToggle, onSelect, onAction, onBulk, onKey }: {
    side: Side;
    title: string;
    files: FileChange[];
    /** How many Git reported; more than `files` when the list was cut off. */
    total: number;
    selected: string | null;
    unsaved: ReadonlySet<string>;
    collapsed: boolean;
    onToggle: () => void;
    onSelect: (file: FileChange) => void;
    onAction: (file: FileChange) => void;
    onBulk: () => void;
    onKey: (event: KeyboardEvent, file: FileChange) => void;
  } = $props();

  const verb = $derived(side === "staged" ? "Unstage" : "Stage");
  const movable = $derived(side === "staged" ? files.length > 0 : files.some(canStage));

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
</script>

<section class="section" aria-label={title}>
  <header>
    <button class="toggle" aria-expanded={!collapsed} onclick={onToggle}>
      <span class="chevron" class:open={!collapsed} aria-hidden="true">▸</span>
      {title}
      <span class="count">{total}</span>
    </button>
    {#if movable}
      <button class="bulk" title="{verb} every file{side === 'unstaged' ? ' except conflicts' : ''}" onclick={onBulk}>{verb} all</button>
    {/if}
  </header>
  {#if !collapsed}
    {#if total > files.length}
      <p class="warn">Showing the first {files.length.toLocaleString()}. Use a terminal to see the rest.</p>
    {/if}
    <ul aria-label={title}>
      {#each files as file (file.path)}
        {@const current = file.path === selected}
        <li class:selected={current}>
          <button class="file" data-side={side} data-path={file.path} aria-current={current} onclick={() => onSelect(file)} onkeydown={(event) => onKey(event, file)}>
            <code class="status s-{file.status === '?' ? 'untracked' : file.status}" title={STATUS_NAMES[file.status] ?? file.status}>{file.status}</code>
            <span class="path">{file.originalPath ? `${file.originalPath} → ` : ""}{file.path}{#if unsaved.has(file.path)}<span class="unsaved" title="Unsaved edits"> ●</span>{/if}</span>
            <span class="counts">
              {#if file.binary}binary{:else if file.added !== null}<span class="added">+{file.added}</span> <span class="deleted">−{file.deleted}</span>{/if}
            </span>
          </button>
          {#if canStage(file)}
            <button class="act" title="{verb} {file.path}" aria-label="{verb} {file.path}" onclick={() => onAction(file)}>{side === "staged" ? "−" : "+"}</button>
          {:else}
            <span class="act blocked" title="Resolve this conflict in an agent or terminal">!</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .section {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2) 0 0;
    border-bottom: 1px solid var(--border);
  }
  .toggle {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
    padding: var(--space-1) var(--space-2);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    text-align: left;
    background: none;
    border: 0;
    border-radius: 0;
  }
  .chevron {
    display: inline-block;
    transition: transform 0.1s;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .count {
    font-weight: 400;
  }
  .bulk {
    flex: none;
    padding: 0 var(--space-2);
    font-size: 11px;
  }
  .warn {
    margin: 0;
    padding: var(--space-1) var(--space-3);
    font-size: 12px;
    color: var(--warn);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
    display: flex;
    align-items: flex-start;
  }
  li.selected {
    background: var(--selected);
  }
  .file {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    gap: 0 var(--space-2);
    min-width: 0;
    padding: 2px var(--space-2) 2px var(--space-3);
    font-size: 12px;
    text-align: left;
    background: none;
    border: 0;
    border-radius: 0;
  }
  .file:hover:not(:disabled) {
    background: none;
  }
  .act {
    flex: none;
    width: 20px;
    height: 20px;
    margin: 0 var(--space-2) 0 0;
    padding: 0;
    font-size: 13px;
    line-height: 18px;
    text-align: center;
    visibility: hidden;
  }
  li:hover .act,
  li.selected .act,
  li:focus-within .act {
    visibility: visible;
  }
  .blocked {
    color: var(--danger);
    cursor: help;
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
  .unsaved {
    color: var(--accent);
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
</style>
