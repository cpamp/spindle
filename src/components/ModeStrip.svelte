<script lang="ts">
  // The thin strip at the far left: switches between the Agents, Git and Settings tabs.
  import agentsIcon from "../assets/icons/agents.svg?no-inline";
  import gitIcon from "../assets/icons/git.svg?no-inline";
  import settingsIcon from "../assets/icons/settings.svg?no-inline";
  import { ui } from "../state/ui.svelte";

  let { onGit }: { onGit: () => void } = $props();
</script>

<div class="strip" role="group" aria-label="Views">
  <button class:active={ui.panesVisible} aria-pressed={ui.panesVisible} title="Agents" aria-label="Agents" onclick={() => ui.closeReview()}>
    <span class="icon" aria-hidden="true" style:mask-image={`url("${agentsIcon}")`}></span>
  </button>
  <button class:active={!!ui.review} aria-pressed={!!ui.review} title="Git (Ctrl+Shift+G)" aria-label="Git" onclick={() => { if (!ui.review) onGit(); }}>
    <span class="icon" aria-hidden="true" style:mask-image={`url("${gitIcon}")`}></span>
  </button>
  <button class="pinned" class:active={ui.settingsOpen} aria-pressed={ui.settingsOpen} title="Settings" aria-label="Settings" onclick={() => ui.openSettings()}>
    <span class="icon" aria-hidden="true" style:mask-image={`url("${settingsIcon}")`}></span>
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
  .icon {
    width: 20px;
    height: 20px;
    background-color: currentColor;
    mask-size: contain;
    mask-repeat: no-repeat;
    mask-position: center;
  }
</style>
