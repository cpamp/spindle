<script lang="ts">
  // An agent's state in one fixed-size slot: the status dot, or an attention mark in its place
  // (filled for confirmed provider events, dashed for fallback signals like the bell).
  import { attentionLabel, dotState } from "../features/sessions/status";
  import type { Attention, SessionInfo } from "../services/sessions";

  let { session, attention }: { session: SessionInfo | undefined; attention: Attention | null } = $props();
</script>

<span class="slot">
  {#if attention}
    <span class="mark" class:weak={attention.strength !== "hook"} role="img" aria-label="Needs attention: {attentionLabel(attention)}" title={attentionLabel(attention)}>!</span>
  {:else}
    <span class="dot {dotState(session)}" aria-hidden="true"></span>
  {/if}
</span>

<style>
  .slot {
    display: grid;
    flex: none;
    place-items: center;
    width: 14px;
    height: 14px;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 13px;
    height: 13px;
    box-sizing: border-box;
    font-size: 9px;
    font-weight: 700;
    line-height: 1;
    color: var(--bg);
    background: var(--attention);
    border: 1.5px solid var(--attention);
    border-radius: 50%;
  }
  .mark.weak {
    color: var(--attention);
    background: none;
    border-style: dashed;
  }
</style>
