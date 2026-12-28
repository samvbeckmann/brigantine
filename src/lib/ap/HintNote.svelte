<script lang="ts">
  // What a hint says about one of the slot's locations: the item there and
  // who it is for, with the priority when the server gave one. Shown where a
  // location is expanded: the In Logic list and map popups.
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import { HINT_STATUS_LABEL, itemClass, type HintView } from "./types";
  import { opens, opensLabel } from "../ut/opens.svelte";

  let { hint }: { hint: HintView } = $props();
  const n = $derived(opens.of(hint));
</script>

<div class="note">
  <span class="head"
    ><HintIcon size={13} aria-hidden="true" /> Hint{#if hint.status !== 0}<span class="tag">{HINT_STATUS_LABEL[hint.status] ?? hint.status}</span>{/if}</span
  >
  <p><span class={itemClass(hint.item_flags)}>{hint.item}</span> {hint.receiving_me ? "(yours)" : `for ${hint.receiving}`}</p>
  {#if n}<p class="opens">{opensLabel(n, hint.receiving)}</p>{/if}
</div>

<style>
  /* Boxed like the logic explanations, edged in the hint color. */
  .note {
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3);
    margin: var(--space-1) 0 var(--space-2);
    border-left: 2px solid var(--hint);
    background: var(--bg-field);
    border-radius: 0 var(--radius) var(--radius) 0;
  }
  p {
    margin: var(--space-1) 0 0;
  }
  .opens {
    color: var(--text-dim);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-weight: 600;
    color: var(--hint);
  }
  .tag {
    margin-left: auto;
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
</style>
