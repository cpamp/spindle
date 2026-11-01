<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { FONT_SIZE_MAX, FONT_SIZE_MIN, QUIET_SECONDS_MAX } from "../../services/settings";
  import { settingsStore } from "../../state/settings.svelte";

  const current = untrack(() => settingsStore.settings);
  let worktreeLocation = $state(current.worktreeLocation ?? "");
  let claudeCode = $state(current.providerPaths.claudeCode ?? "");
  let codex = $state(current.providerPaths.codex ?? "");
  let fontFamily = $state(current.terminal.fontFamily);
  let fontSize = $state(current.terminal.fontSize);
  let notify = $state(current.notifications.enabled);
  let bell = $state(current.notifications.bell);
  let quietSeconds = $state(current.notifications.quietSeconds);

  async function submit() {
    await settingsStore.save({
      worktreeLocation: worktreeLocation || null,
      providerPaths: { claudeCode: claudeCode || null, codex: codex || null },
      terminal: { fontFamily, fontSize },
      notifications: { enabled: notify, bell, quietSeconds },
    });
  }
</script>

<FormDialog title="Settings" submitLabel="Save" onSubmit={submit}>
  <fieldset>
    <legend>Provider executables</legend>
    <label>Claude Code<input bind:value={claudeCode} placeholder="claude (from PATH)" spellcheck="false" /></label>
    <label>Codex CLI<input bind:value={codex} placeholder="codex (from PATH)" spellcheck="false" /></label>
    <p class="hint">Full .exe or .cmd path without quotes. Applies to the next start.</p>
  </fieldset>
  <label>Worktree base folder<input bind:value={worktreeLocation} placeholder="Default: sibling &lt;repo&gt;.worktrees folder" spellcheck="false" /></label>
  <p class="hint">Optional full path. New worktrees use a branch slug inside this folder.</p>
  <fieldset>
    <legend>Terminal</legend>
    <label>Font family<input bind:value={fontFamily} required spellcheck="false" /></label>
    <label>Font size<input type="number" bind:value={fontSize} min={FONT_SIZE_MIN} max={FONT_SIZE_MAX} required /></label>
  </fieldset>
  <fieldset>
    <legend>Attention</legend>
    <label class="check"><input type="checkbox" bind:checked={notify} /> Show OS notifications for agents in the background</label>
    <label class="check"><input type="checkbox" bind:checked={bell} /> Treat the terminal bell as a possible signal</label>
    <label>Flag output that goes quiet after (seconds, 0 = off)
      <input type="number" bind:value={quietSeconds} min="0" max={QUIET_SECONDS_MAX} required />
    </label>
    <p class="hint">Badges always show. Claude Code and Codex report events through session-only hooks; bell and quiet are weaker guesses.</p>
  </fieldset>
</FormDialog>

<style>
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin: 0;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  legend {
    padding: 0 4px;
    font-size: 11px;
    color: var(--muted);
  }
</style>
