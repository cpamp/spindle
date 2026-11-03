<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createAgent, updateAgent, type Agent, type ProviderId } from "../../services/agents";
  import { settingsStore } from "../../state/settings.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { joinArgs, splitArgs } from "../sessions/args";
  import { formatEnv, parseEnv } from "./env";
  import { randomAgentName } from "./names";

  const CHOICES: { id: ProviderId; label: string; icon: string }[] = [
    { id: "claude_code", label: "Claude", icon: "M12 3v18M3 12h18M5.6 5.6l12.8 12.8M18.4 5.6 5.6 18.4" },
    { id: "codex", label: "Codex", icon: "M3 5h18v14H3zM7 9l3 3-3 3M12 15h5" },
    { id: "cursor", label: "Cursor", icon: "M5 3l14 9-6 1.5L9.5 20z" },
    { id: "custom", label: "Custom", icon: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4" },
  ];

  let { workspaceId, agent }: { workspaceId: string; agent?: Agent } = $props();
  const initial = untrack(() => agent);
  let name = $state(initial?.name ?? randomAgentName(treeStore.tree.agents.map((a) => a.name)));
  let provider = $state<ProviderId>(initial?.provider ?? "claude_code");
  let executable = $state(initial?.executable ?? "");
  let args = $state(joinArgs(initial?.extraArgs ?? []));
  let env = $state(formatEnv(initial?.envOverrides ?? {}));
  let sessionId = $state(initial?.lastProviderSessionId ?? "");
  let notifications = $state(initial?.notificationsEnabled ?? true);
  // Editing is how these options are reached at all, so it starts with them open.
  let advanced = $state(!!initial);
  const info = $derived(treeStore.provider(provider));
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === workspaceId));
  const isCustom = $derived(provider === "custom");

  function choose(id: ProviderId) {
    // What was typed for a custom command still gets submitted, so it must stay visible.
    if (isCustom && (args.trim() || env.trim())) advanced = true;
    provider = id;
  }

  async function submit() {
    const common = {
      name,
      executable: provider === "custom" ? executable : null,
      extraArgs: splitArgs(args),
      envOverrides: parseEnv(env),
    };
    if (initial) {
      await updateAgent(initial.id, {
        ...common,
        lastProviderSessionId: sessionId.trim() || null,
        notificationsEnabled: notifications,
      });
    }
    else await createAgent({ ...common, provider, workspaceId });
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit agent" : "New agent"} submitLabel={initial ? "Save" : "Create agent"} onSubmit={submit}>
  <label>Name<input bind:value={name} required onfocus={(e) => { if (!initial) e.currentTarget.select(); }} /></label>
  <div class="providers" role="radiogroup" aria-label="Provider">
    {#each CHOICES as choice (choice.id)}
      <label class="provider" class:selected={provider === choice.id} class:locked={!!initial} title={treeStore.providerName(choice.id)}>
        <input type="radio" name="provider" value={choice.id} checked={provider === choice.id} disabled={!!initial} onchange={() => choose(choice.id)} />
        <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path d={choice.icon} /></svg>
        {choice.label}
      </label>
    {/each}
  </div>
  <button
    type="button"
    class="disclosure"
    aria-expanded={advanced || isCustom}
    disabled={isCustom}
    title={isCustom ? "A custom command needs these options" : undefined}
    onclick={() => (advanced = !advanced)}
  >
    <span class="chevron" class:open={advanced || isCustom} aria-hidden="true">▸</span>
    Advanced options
  </button>
  {#if advanced || isCustom}
    {#if isCustom}
      <label>Executable<input bind:value={executable} placeholder={settingsStore.platform.shellExample} required spellcheck="false" /></label>
    {:else}
      <p class="hint">The {info?.displayName} executable comes from PATH or Settings.</p>
    {/if}
    <label>Extra arguments<input bind:value={args} placeholder='--model "model name"' spellcheck="false" /></label>
    <label>Environment overrides<textarea bind:value={env} placeholder="NAME=value (one per line)" rows="3" spellcheck="false"></textarea></label>
    {#if initial && info && info.sessionIds !== "unsupported"}
      <label>Session ID<input bind:value={sessionId} placeholder="None" spellcheck="false" /></label>
      <p class="hint">
        {#if info.sessionIds === "assigned"}
          Assigned at each new session and used by Resume. Change it only to resume a different conversation.
        {:else}
          {info.displayName} doesn't report its session ID to the app. Enter a conversation's ID (a UUID) to enable Resume.
        {/if}
      </p>
    {/if}
    {#if initial}
      <label class="check"><input type="checkbox" bind:checked={notifications} /> OS notifications when this agent needs attention</label>
    {/if}
  {/if}
  <p class="hint">Runs in {workspace?.path}. Changes apply to the next start.</p>
</FormDialog>

<style>
  .providers {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .provider {
    position: relative;
    align-items: center;
    justify-content: center;
    gap: 6px;
    aspect-ratio: 1;
    font-size: 12px;
    color: var(--text);
    cursor: pointer;
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  .provider:hover {
    background: var(--hover);
  }
  .provider.selected {
    background: var(--selected);
    border-color: var(--accent);
  }
  .provider:focus-within {
    outline: 1px solid var(--accent);
  }
  .provider.locked {
    cursor: default;
    background: none;
    opacity: 0.5;
  }
  .provider.locked.selected {
    background: var(--selected);
    opacity: 1;
  }
  /* Still the real radio, for keyboard use and screen readers. */
  .provider input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .disclosure {
    align-self: flex-start;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    font-size: 12px;
    color: var(--accent);
    background: none;
    border: 0;
  }
  .disclosure:hover:not(:disabled) {
    background: none;
    text-decoration: underline;
  }
  .chevron {
    width: 12px;
    height: 14px;
    overflow: hidden;
    font-size: 13px;
    line-height: 14px;
    text-align: center;
    transition: transform 80ms;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
</style>
