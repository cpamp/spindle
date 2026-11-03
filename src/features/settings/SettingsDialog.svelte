<script lang="ts">
  import { untrack } from "svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { settingsStore } from "../../state/settings.svelte";

  const current = untrack(() => settingsStore.settings);
  const platform = $derived(settingsStore.platform);
  const limits = $derived(platform.settingsLimits);
  let worktreeLocation = $state(current.worktreeLocation ?? "");
  let claudeCode = $state(current.providerPaths.claudeCode ?? "");
  let codex = $state(current.providerPaths.codex ?? "");
  let cursor = $state(current.providerPaths.cursor ?? "");
  let fontFamily = $state(current.terminal.fontFamily);
  let fontSize = $state(current.terminal.fontSize);
  let notify = $state(current.notifications.enabled);
  let bell = $state(current.notifications.bell);
  let quietSeconds = $state(current.notifications.quietSeconds);
  let theme = $state(current.appearance.theme);

  async function submit() {
    await settingsStore.save({
      worktreeLocation: worktreeLocation || null,
      providerPaths: { claudeCode: claudeCode || null, codex: codex || null, cursor: cursor || null },
      terminal: { fontFamily, fontSize },
      notifications: { enabled: notify, bell, quietSeconds },
      appearance: { theme },
    });
  }
</script>

<FormDialog title="Settings" submitLabel="Save" onSubmit={submit}>
  <fieldset>
    <legend>Provider executables</legend>
    <label>Claude Code<input bind:value={claudeCode} placeholder="claude (from PATH)" spellcheck="false" /></label>
    <label>Codex CLI<input bind:value={codex} placeholder="codex (from PATH)" spellcheck="false" /></label>
    <label>Cursor Agent<input bind:value={cursor} placeholder="cursor-agent (from PATH)" spellcheck="false" /></label>
    <p class="hint">{platform.executableHint} Applies to the next start.</p>
  </fieldset>
  <FolderInput label="Worktree base folder" bind:value={worktreeLocation} placeholder="Default: sibling &lt;repo&gt;.worktrees folder" />
  <p class="hint">Optional full path. New worktrees use a branch slug inside this folder.</p>
  <fieldset>
    <legend>Appearance</legend>
    <label>Theme
      <select bind:value={theme}>
        <option value="dark">Dark</option>
        <option value="light">Light</option>
      </select>
    </label>
  </fieldset>
  <fieldset>
    <legend>Terminal</legend>
    <label>Font family<input bind:value={fontFamily} required spellcheck="false" /></label>
    <label>Font size<input type="number" bind:value={fontSize} min={limits.fontSizeMin} max={limits.fontSizeMax} required /></label>
  </fieldset>
  <fieldset>
    <legend>Attention</legend>
    <label class="check"><input type="checkbox" bind:checked={notify} /> Show OS notifications for agents in the background</label>
    <label class="check"><input type="checkbox" bind:checked={bell} /> Treat the terminal bell as a possible signal</label>
    <label>Flag output that goes quiet after (seconds, 0 = off)
      <input type="number" bind:value={quietSeconds} min="0" max={limits.quietSecondsMax} required />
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
