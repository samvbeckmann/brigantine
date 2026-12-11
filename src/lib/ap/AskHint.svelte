<script lang="ts">
  // "Ask for a hint" on one of a slot's checks: a full-width button that
  // confirms (command, slot, point cost) before sending !hint_location.
  // Shared by the In Logic list and map popups; hidden by the preference.
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import { ap } from "./store.svelte";
  import { apClient } from "./client";
  import type { SlotView } from "./types";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";
  import { prefs } from "../prefs.svelte";

  let { slot, location }: { slot: SlotView; location: string } = $props();

  /** What a hint costs this slot, as the server works it out. */
  const cost = $derived.by(() => {
    const pct = ap.room?.hint_cost ?? 0;
    return pct <= 0 ? 0 : Math.max(1, Math.floor((pct * slot.total) / 100));
  });
  const short = $derived(cost > slot.hint_points);

  let asking = $state(false);
  let note: string | null = $state(null);

  async function send() {
    asking = false;
    try {
      await apClient.say(slot.id, `!hint_location ${location}`);
      note = "Asked. The hint appears in the Hints panel.";
    } catch (e) {
      note = String(e);
    }
  }
</script>

{#if prefs.askHints}
  <button
    class="ask"
    title={short ? `A hint costs ${cost} points; ${slot.name} has ${slot.hint_points}.` : null}
    disabled={short}
    onclick={() => (asking = true)}
  ><HintIcon size={13} aria-hidden="true" /> Ask for a hint{cost ? ` (${cost} points)` : ""}</button>
  {#if note}<p class="note">{note}</p>{/if}
  <ConfirmDialog
    open={asking}
    title="Ask for a hint?"
    confirmLabel={cost ? `Spend ${cost} points` : "Ask"}
    oncancel={() => (asking = false)}
    onconfirm={send}
  >
    <p>Sends <code>!hint_location {location}</code> as {slot.name}.</p>
    <p>{cost ? `Costs ${cost} of ${slot.name}'s ${slot.hint_points} hint points.` : "Hints are free on this server."}</p>
  </ConfirmDialog>
{/if}

<style>
  /* Full width under the explanation, in the hint color. */
  .ask {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    width: 100%;
    margin-top: var(--space-1);
    font: inherit;
    font-size: var(--text-sm);
    color: var(--hint);
    background: none;
    border: 1px solid color-mix(in srgb, var(--hint) 45%, transparent);
    border-radius: var(--radius);
    padding: var(--space-1) var(--space-3);
    cursor: pointer;
  }
  .ask:hover:not(:disabled) {
    background: color-mix(in srgb, var(--hint) 12%, transparent);
  }
  .ask:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .note {
    margin: var(--space-1) 0 0;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
</style>
