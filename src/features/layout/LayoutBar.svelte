<script lang="ts">
  // Split-view presets (Spec §9) and the shortcut help.
  import { ui } from "../../state/ui.svelte";
  import { presetActive, PRESETS, type Preset } from "./layout";

  /** Pane rectangles inside a 16×12 icon box. */
  function rects({ arrangement, count }: Preset): { x: number; y: number; w: number; h: number }[] {
    if (arrangement === "grid") return [0, 1, 2, 3].map((i) => ({ x: (i % 2) * 8, y: Math.floor(i / 2) * 6, w: 8, h: 6 }));
    return Array.from({ length: count }, (_, i) =>
      arrangement === "columns"
        ? { x: (16 / count) * i, y: 0, w: 16 / count, h: 12 }
        : { x: 0, y: (12 / count) * i, w: 16, h: 12 / count },
    );
  }
</script>

<div class="bar" role="toolbar" aria-label="Pane layout">
  <span class="caption">Layout</span>
  {#each PRESETS as preset (preset.label)}
    {@const active = presetActive(ui.layout, preset)}
    <button
      class="preset"
      class:active
      title={preset.label}
      aria-label={preset.label}
      aria-pressed={active}
      onclick={() => ui.arrange(preset.arrangement, preset.count)}
    >
      <svg viewBox="-1 -1 18 14" width="18" height="14" aria-hidden="true">
        {#each rects(preset) as r, i (i)}
          <rect x={r.x} y={r.y} width={r.w} height={r.h} rx="0.8" />
        {/each}
      </svg>
    </button>
  {/each}
  <span class="hint" title="Toggle split view">Ctrl+Shift+S</span>
  <span class="spacer"></span>
  <button class="help" title="Keyboard shortcuts (Ctrl+Shift+/)" aria-label="Keyboard shortcuts" onclick={() => ui.open({ kind: "shortcuts" })}>?</button>
</div>

<style>
  .bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
    height: 28px;
    padding: 0 var(--space-2) 0 var(--space-3);
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .caption {
    margin-right: var(--space-1);
    font-size: 11px;
    color: var(--muted);
  }
  .preset {
    display: grid;
    place-items: center;
    width: 26px;
    height: 20px;
    padding: 0;
    background: none;
    border-color: transparent;
  }
  .preset rect {
    fill: none;
    stroke: var(--muted);
    stroke-width: 1;
  }
  .preset.active {
    background: var(--selected);
    border-color: var(--border);
  }
  .preset.active rect {
    stroke: var(--accent);
  }
  .hint {
    margin-left: var(--space-1);
    font-size: 11px;
    color: var(--muted);
  }
  .spacer {
    flex: 1;
  }
  .help {
    width: 22px;
    height: 20px;
    padding: 0;
    line-height: 1;
  }
</style>
