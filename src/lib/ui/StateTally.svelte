<script lang="ts">
  // An area's checks by state: an icon and count each, in the state's color.
  // On In Logic's area headers and the map popup's title.
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import StateIcon, { STATE_LABEL, type StateKind } from "./StateIcon.svelte";

  let { tally, hinted = 0 }: { tally: { k: StateKind; n: number }[]; hinted?: number } = $props();
</script>

<span class="tally">
  {#if hinted}<span class="hinted" title="{hinted} hinted"><HintIcon size={13} aria-hidden="true" /><span class="num">{hinted}</span></span>{/if}
  {#each tally as t (t.k)}
    <span class={t.k} title="{t.n} {STATE_LABEL[t.k].toLowerCase()}"><StateIcon kind={t.k} /><span class="num">{t.n}</span></span>
  {/each}
</span>

<style>
  .tally {
    flex: none;
    margin-left: auto;
    display: flex;
    gap: var(--space-3);
    font-weight: normal;
    letter-spacing: 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .tally > span {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .num {
    font-weight: 600;
  }
  .hinted :global(svg) {
    color: var(--hint);
  }
  .in :global(svg) {
    color: var(--pin-normal);
  }
  .break :global(svg) {
    color: var(--pin-sequence);
  }
  .out :global(svg) {
    color: var(--pin-none);
  }
  .inspect :global(svg) {
    color: var(--pin-inspect);
  }
</style>
