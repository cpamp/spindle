<script lang="ts">
  // The Settings screen. It stays mounted while hidden, so unsaved edits survive switching tabs.
  import { untrack } from "svelte";
  import FolderInput from "../../components/FolderInput.svelte";
  import { errorMessage } from "../../services/sessions";
  import type { AppSettings } from "../../services/settings";
  import { settingsStore } from "../../state/settings.svelte";

  function toDraft(settings: AppSettings) {
    return {
      worktreeLocation: settings.worktreeLocation ?? "",
      featureLocation: settings.featureLocation ?? "",
      claudeCode: settings.providerPaths.claudeCode ?? "",
      codex: settings.providerPaths.codex ?? "",
      cursor: settings.providerPaths.cursor ?? "",
      fontFamily: settings.terminal.fontFamily,
      fontSize: settings.terminal.fontSize,
      notify: settings.notifications.enabled,
      bell: settings.notifications.bell,
      quietSeconds: settings.notifications.quietSeconds,
      theme: settings.appearance.theme,
    };
  }

  const platform = $derived(settingsStore.platform);
  const limits = $derived(platform.settingsLimits);
  let draft = $state(toDraft(untrack(() => settingsStore.settings)));
  let busy = $state(false);
  let saved = $state(false);
  let error = $state<string | null>(null);
  const dirty = $derived(JSON.stringify(draft) !== JSON.stringify(toDraft(settingsStore.settings)));

  /** Discards edits and shows what is saved: on load, after a save (it normalizes), on Revert. */
  function reset() {
    draft = toDraft(settingsStore.settings);
  }

  $effect(reset);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    saved = false;
    error = null;
    try {
      await settingsStore.save({
        worktreeLocation: draft.worktreeLocation || null,
        featureLocation: draft.featureLocation || null,
        providerPaths: { claudeCode: draft.claudeCode || null, codex: draft.codex || null, cursor: draft.cursor || null },
        terminal: { fontFamily: draft.fontFamily, fontSize: draft.fontSize },
        notifications: { enabled: draft.notify, bell: draft.bell, quietSeconds: draft.quietSeconds },
        appearance: { theme: draft.theme },
      });
      saved = true;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="screen" aria-labelledby="settings-title" onsubmit={submit}>
  <div class="scroll">
    <div class="fields">
      <h2 id="settings-title">Settings</h2>
      <fieldset>
        <legend>Provider executables</legend>
        <label>Claude Code<input bind:value={draft.claudeCode} placeholder="claude (from PATH)" spellcheck="false" /></label>
        <label>Codex CLI<input bind:value={draft.codex} placeholder="codex (from PATH)" spellcheck="false" /></label>
        <label>Cursor Agent<input bind:value={draft.cursor} placeholder="cursor-agent (from PATH)" spellcheck="false" /></label>
        <p class="hint">{platform.executableHint} Applies to the next start.</p>
      </fieldset>
      <FolderInput label="Worktree base folder" bind:value={draft.worktreeLocation} placeholder="Default: sibling &lt;repo&gt;.worktrees folder" />
      <p class="hint">Optional full path. New worktrees use a branch slug inside this folder.</p>
      <FolderInput label="Feature base folder" bind:value={draft.featureLocation} placeholder="Default: a features folder in your home folder" />
      <p class="hint">Optional full path. Each new feature gets a folder here holding its repos' worktrees, where feature-level agents run.</p>
      <fieldset>
        <legend>Appearance</legend>
        <label>Theme
          <select bind:value={draft.theme}>
            <option value="dark">Dark</option>
            <option value="light">Light</option>
          </select>
        </label>
      </fieldset>
      <fieldset>
        <legend>Terminal</legend>
        <label>Font family<input bind:value={draft.fontFamily} required spellcheck="false" /></label>
        <label>Font size<input type="number" bind:value={draft.fontSize} min={limits.fontSizeMin} max={limits.fontSizeMax} required /></label>
      </fieldset>
      <fieldset>
        <legend>Attention</legend>
        <label class="check"><input type="checkbox" bind:checked={draft.notify} /> Show OS notifications for agents in the background</label>
        <label class="check"><input type="checkbox" bind:checked={draft.bell} /> Treat the terminal bell as a possible signal</label>
        <label>Flag output that goes quiet after (seconds, 0 = off)
          <input type="number" bind:value={draft.quietSeconds} min="0" max={limits.quietSecondsMax} required />
        </label>
        <p class="hint">Badges always show. Claude Code and Codex report events through session-only hooks; bell and quiet are weaker guesses.</p>
      </fieldset>
    </div>
  </div>
  <footer>
    <div class="actions">
      <span class="outcome">
        {#if error}<span class="error" role="alert">{error}</span>
        {:else if dirty}<span class="hint">Unsaved changes</span>
        {:else if saved}<span class="hint" role="status">Saved</span>{/if}
      </span>
      <button type="button" disabled={busy || !dirty} onclick={() => { reset(); error = null; }}>Revert</button>
      <button type="submit" class="primary" disabled={busy || !dirty}>Save</button>
    </div>
  </footer>
</form>

<style>
  .screen {
    display: flex;
    flex-direction: column;
    gap: 0;
    height: 100%;
    min-height: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--space-4);
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-width: 640px;
    margin: 0 auto;
  }
  h2 {
    margin: 0 0 var(--space-1);
    font-size: 14px;
    letter-spacing: normal;
    text-transform: none;
    color: var(--text);
  }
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
  footer {
    flex: none;
    padding: var(--space-2) var(--space-4);
    background: var(--panel);
    border-top: 1px solid var(--border);
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    max-width: 640px;
    margin: 0 auto;
  }
  .outcome {
    flex: 1;
    min-width: 0;
  }
</style>
