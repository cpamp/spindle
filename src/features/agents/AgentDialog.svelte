<script lang="ts">
  import { untrack } from "svelte";
  import ChoiceTiles from "../../components/ChoiceTiles.svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createAgent, updateAgent, type Agent, type ProviderId } from "../../services/agents";
  import { isLive } from "../../services/sessions";
  import { sessionStore } from "../../state/sessions.svelte";
  import { settingsStore } from "../../state/settings.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { ui } from "../../state/ui.svelte";
  import { start } from "./actions";
  import { joinArgs, splitArgs } from "../sessions/args";
  import { formatEnv, parseEnv } from "./env";
  import { randomAgentName } from "./names";
  import { ORGANIZER_STATUS_TEXT, organizerStatus } from "./organizer";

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
  let organizer = $state(initial?.organizerMcpEnabled ?? false);
  // Editing is how these options are reached at all, so it starts with them open.
  let advanced = $state(!!initial);
  const info = $derived(treeStore.provider(provider));
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === workspaceId));
  const session = $derived(initial ? sessionStore.forAgent(initial.id) : undefined);
  const live = $derived(session ? isLive(session) : false);
  const isCustom = $derived(provider === "custom");
  const organizerSupported = $derived(!!info?.organizerMcp);
  const organizerNow = $derived(organizerStatus(initial?.organizerMcpEnabled ?? false, info, session));
  const createdBy = $derived(initial?.createdByAgentId ? treeStore.tree.agents.find((a) => a.id === initial.createdByAgentId) : undefined);

  $effect(() => {
    if (live) sessionId = session?.providerSessionId ?? "";
  });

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
        organizerMcpEnabled: organizer && organizerSupported,
      });
    }
    else {
      const created = await createAgent({ ...common, provider, workspaceId, organizerMcpEnabled: organizer && organizerSupported });
      await treeStore.refresh();
      // A new agent is started and shown right away; `start` reports its own failures.
      if (workspace) ui.reveal(treeStore.pathTo(workspace));
      if (workspace && !workspace.missing) void start(created.id, "new");
      else ui.select(created.id);
      return;
    }
    await treeStore.refresh();
  }
</script>

<FormDialog title={initial ? "Edit agent" : "New agent"} submitLabel={initial ? "Save" : "Create agent"} onSubmit={submit}>
  <label>Name<input bind:value={name} required onfocus={(e) => { if (!initial) e.currentTarget.select(); }} /></label>
  <ChoiceTiles
    label="Provider"
    name="provider"
    choices={CHOICES.map((c) => ({ ...c, title: treeStore.providerName(c.id), disabled: !!initial }))}
    value={provider}
    onchange={choose}
  />
  <label class="check" title={organizerSupported ? undefined : ORGANIZER_STATUS_TEXT.unsupported}>
    <input type="checkbox" bind:checked={organizer} disabled={!organizerSupported} /> Organizer MCP
  </label>
  {#if organizer && organizerSupported}
    <p class="hint">
      Lets this agent create features and worktrees in its project, start agents there with a prompt, check on them
      and read their output, and send prompts to or stop the agents it started. Anything this agent runs (its shell
      commands too) can use this access while it runs.{#if initial} Applies from the next launch; turning it off revokes
      access at once.{/if}
    </p>
  {:else if !organizerSupported}
    <p class="hint">{ORGANIZER_STATUS_TEXT.unsupported}</p>
  {/if}
  {#if initial && organizerSupported && organizerNow !== "off"}
    <p class="hint">Status: {ORGANIZER_STATUS_TEXT[organizerNow]}</p>
  {/if}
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
      <label>Session ID<input bind:value={sessionId} disabled={live} placeholder="None" spellcheck="false" /></label>
      <p class="hint">
        {#if info.sessionIds === "assigned"}
          Assigned at launch and updated when conversation hooks report a change. Used by Resume. Change it only to resume a different conversation.
        {:else if info.sessionIds === "reported"}
          Saved automatically by the organizer's trusted SessionStart hook. Review and trust it in Codex /hooks, then send a prompt. Turn notifications alone cannot identify a resumable conversation. Enter a saved conversation UUID to resume it.
        {:else}
          {info.displayName} doesn't report its session ID to the app. Enter a conversation's ID (a UUID) to enable Resume.
        {/if}
      </p>
    {/if}
    {#if initial}
      <label class="check"><input type="checkbox" bind:checked={notifications} /> OS notifications when this agent needs attention</label>
    {/if}
    {#if createdBy}
      <p class="hint">Started by {createdBy.name} through Organizer MCP.</p>
    {/if}
  {/if}
  <p class="hint">Runs in {workspace?.path}. {initial ? "Changes apply to the next start." : "Starts as soon as it is created."}</p>
</FormDialog>

<style>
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
