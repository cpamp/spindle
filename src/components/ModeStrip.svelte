<script lang="ts">
  // The thin strip at the far left: switches between the Agents, Git and Settings tabs.
  import { ui } from "../state/ui.svelte";

  let { onGit }: { onGit: () => void } = $props();
</script>

<div class="strip" role="group" aria-label="Views">
  <button class:active={ui.panesVisible} aria-pressed={ui.panesVisible} title="Agents" aria-label="Agents" onclick={() => ui.closeReview()}>
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M7 9l3 3-3 3M13 15h4" />
    </svg>
  </button>
  <button class:active={!!ui.review} aria-pressed={!!ui.review} title="Git (Ctrl+Shift+G)" aria-label="Git" onclick={() => { if (!ui.review) onGit(); }}>
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <circle cx="7" cy="5" r="2" />
      <circle cx="7" cy="19" r="2" />
      <circle cx="17" cy="8" r="2" />
      <path d="M7 7v10M17 10c0 4-10 3-10 7" />
    </svg>
  </button>
  <button class="pinned" class:active={ui.settingsOpen} aria-pressed={ui.settingsOpen} title="Settings" aria-label="Settings" onclick={() => ui.openSettings()}>
    <svg class="gear" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <path d="M9.1 4.98V1.5h5.8v3.48L17.78 7.07 21.09 6 22.88 11.51 19.58 12.59 18.48 15.98 20.52 18.79 15.83 22.2 13.78 19.39H10.22L8.17 22.2 3.48 18.79 5.52 15.98 4.42 12.59 1.12 11.51 2.91 6 6.22 7.07z" />
      <circle cx="12" cy="12" r="3" />
    </svg>
  </button>
</div>

<style>
  .strip {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) 0;
    background: var(--panel);
    border-right: 1px solid var(--border);
  }
  button {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    color: var(--muted);
    background: none;
    border-color: transparent;
  }
  button.pinned {
    margin-top: auto;
  }
  button.active {
    color: var(--accent);
    background: var(--selected);
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  /* Square corners keep the teeth blocky. */
  svg.gear {
    stroke-linejoin: miter;
  }
</style>
