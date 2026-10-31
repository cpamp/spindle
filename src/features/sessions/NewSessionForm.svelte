<script lang="ts">
  import { createSession, errorMessage } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { splitArgs } from "./args";

  /** Size used until the terminal view measures itself and resizes the PTY. */
  const INITIAL_SIZE = { cols: 120, rows: 30 };

  const presets = [
    { label: "PowerShell", executable: "powershell.exe", args: "-NoLogo" },
    { label: "cmd", executable: "cmd.exe", args: "" },
    { label: "codex", executable: "codex", args: "" },
  ];

  let executable = $state("");
  let args = $state("");
  let cwd = $state("");
  let error = $state<string | null>(null);
  let starting = $state(false);

  async function start(event: SubmitEvent) {
    event.preventDefault();
    error = null;
    starting = true;
    try {
      const session = await createSession({
        executable,
        args: splitArgs(args),
        cwd,
        ...INITIAL_SIZE,
      });
      sessionStore.select(session.id);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      starting = false;
    }
  }
</script>

<form onsubmit={start} aria-label="New session">
  <h2>New session</h2>
  <div class="presets">
    {#each presets as preset (preset.label)}
      <button
        type="button"
        onclick={() => {
          executable = preset.executable;
          args = preset.args;
        }}>{preset.label}</button
      >
    {/each}
  </div>
  <label>
    Executable
    <input bind:value={executable} placeholder="powershell.exe or C:\path\tool.exe" required spellcheck="false" />
  </label>
  <label>
    Arguments
    <input bind:value={args} placeholder='-a "quoted arg"' spellcheck="false" />
  </label>
  <label>
    Working directory
    <input bind:value={cwd} placeholder="Home folder" spellcheck="false" />
  </label>
  <button type="submit" class="primary" disabled={starting}>{starting ? "Starting…" : "Start"}</button>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  h2 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .presets {
    display: flex;
    gap: 4px;
  }
  .presets button {
    padding: 2px 8px;
    font-size: 11px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
    color: var(--muted);
  }
  .error {
    margin: 0;
    color: var(--danger);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
