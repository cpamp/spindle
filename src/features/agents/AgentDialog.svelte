<script lang="ts">
  import { untrack } from "svelte";
  import FormDialog from "../../components/FormDialog.svelte";
  import { createAgent, updateAgent, type Agent, type ProviderId } from "../../services/agents";
  import { settingsStore } from "../../state/settings.svelte";
  import { treeStore } from "../../state/tree.svelte";
  import { joinArgs, splitArgs } from "../sessions/args";
  import { formatEnv, parseEnv } from "./env";

  let { workspaceId, agent }: { workspaceId: string; agent?: Agent } = $props();
  const initial = untrack(() => agent);
  let name = $state(initial?.name ?? "");
  let provider = $state<ProviderId>(initial?.provider ?? "claude_code");
  let executable = $state(initial?.executable ?? "");
  let args = $state(joinArgs(initial?.extraArgs ?? []));
  let env = $state(formatEnv(initial?.envOverrides ?? {}));
  let sessionId = $state(initial?.lastProviderSessionId ?? "");
  let notifications = $state(initial?.notificationsEnabled ?? true);
  const info = $derived(treeStore.provider(provider));
  const workspace = $derived(treeStore.tree.workspaces.find((w) => w.id === workspaceId));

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
  <label>Name<input bind:value={name} required /></label>
  <label>Provider
    <select bind:value={provider} disabled={!!initial}>
      {#each treeStore.providers as p (p.id)}<option value={p.id}>{p.displayName}</option>{/each}
    </select>
  </label>
  {#if provider === "custom"}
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
  <p class="hint">Runs in {workspace?.path}. Changes apply to the next start.</p>
</FormDialog>
