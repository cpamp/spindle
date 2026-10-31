<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { FONT_SIZE_MAX, FONT_SIZE_MIN } from "../../services/settings";
  import { settingsStore } from "../../state/settings.svelte";

  const current = untrack(() => settingsStore.settings);
  let claudeCode = $state(current.providerPaths.claudeCode ?? "");
  let codex = $state(current.providerPaths.codex ?? "");
  let fontFamily = $state(current.terminal.fontFamily);
  let fontSize = $state(current.terminal.fontSize);

  async function submit() {
    await settingsStore.save({
      providerPaths: { claudeCode: claudeCode || null, codex: codex || null },
      terminal: { fontFamily, fontSize },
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
  <fieldset>
    <legend>Terminal</legend>
    <label>Font family<input bind:value={fontFamily} required spellcheck="false" /></label>
    <label>Font size<input type="number" bind:value={fontSize} min={FONT_SIZE_MIN} max={FONT_SIZE_MAX} required /></label>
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
