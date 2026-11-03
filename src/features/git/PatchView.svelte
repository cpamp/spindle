<script lang="ts">
  // Standard `git diff` output. Lines are text nodes, never HTML, so file contents can't inject
  // markup. They wrap in narrow panes and scroll sideways in wide ones (see ChangesPane's container).
  import { settingsStore } from "../../state/settings.svelte";
  import { parsePatch } from "./patch";
  import { hunkReferences } from "./references";
  import SendToAgent from "./SendToAgent.svelte";

  let { patch, path, workspaceId, repoRoot }: { patch: string; path: string; workspaceId: string; repoRoot: string } = $props();
  const lines = $derived(parsePatch(patch));
  const references = $derived(hunkReferences(lines, path));
</script>

<div class="patch" style:font-family={settingsStore.settings.terminal.fontFamily}>
  <div class="lines">
    {#each lines as line, i (i)}
      <div class="line {line.kind}">{#if references.has(i)}<span class="send"><SendToAgent {workspaceId} {repoRoot} reference={references.get(i)!} /></span>{/if}{line.text}</div>
    {/each}
  </div>
</div>

<style>
  .patch {
    height: 100%;
    overflow: auto;
    font-size: 12px;
    line-height: 1.45;
    background: var(--terminal-bg);
  }
  .line {
    min-height: 1.45em;
    padding: 0 var(--space-3);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .header {
    color: var(--muted);
  }
  .send {
    position: sticky;
    left: var(--space-3);
    display: inline-block;
    margin-right: var(--space-2);
    vertical-align: top;
  }
  .hunk {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .add {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 10%, transparent);
  }
  .delete {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
  }
  .note {
    color: var(--muted);
  }
  @container changes (min-width: 600px) {
    /* As wide as the longest line, so the colored backgrounds reach it when scrolled sideways. */
    .lines {
      width: max-content;
      min-width: 100%;
    }
    .line {
      overflow-wrap: normal;
      white-space: pre;
    }
  }
</style>
