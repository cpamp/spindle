<script lang="ts">
  // The thin strip at the far left: switches between the agents and Git tabs.
  import { ui } from "../state/ui.svelte";

  let { onGit }: { onGit: () => void } = $props();
</script>

<div class="strip" role="group" aria-label="Views">
  <button class:active={!ui.review} aria-pressed={!ui.review} title="Agents" aria-label="Agents" onclick={() => ui.closeReview()}>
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
</style>
