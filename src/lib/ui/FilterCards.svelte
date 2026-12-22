<script lang="ts" module>
  import type { StateKind } from "./StateIcon.svelte";
  export type FilterCard = { key: string; label: string; kind: StateKind; title?: string; on: boolean };
</script>

<script lang="ts">
  // Which checks to list, as a grid of small cards to click: each shows its
  // state's icon and name. On: filled with an accent edge and the icon in its
  // state's color. Off: outlined and dim.
  import StateIcon from "./StateIcon.svelte";

  let { cards, onchange }: { cards: FilterCard[]; onchange: (key: string, on: boolean) => void } = $props();
</script>

<div class="cards" role="group" aria-label="Show">
  {#each cards as c (c.key)}
    <button class="card k-{c.kind}" class:on={c.on} aria-pressed={c.on} title={c.title} onclick={() => onchange(c.key, !c.on)}>
      <StateIcon kind={c.kind} size={16} />
      <span>{c.label}</span>
    </button>
  {/each}
</div>

<style>
  .cards {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-1);
    min-width: 15rem;
  }
  .card {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2);
    font-size: var(--text-sm);
    text-align: left;
    white-space: nowrap;
    color: var(--text-faint);
    background: none;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
  }
  .card:hover {
    color: var(--text-dim);
    background: var(--bg-float-hover);
  }
  .card.on {
    color: var(--text);
    background: var(--bg-selected);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .card.on:hover {
    background: var(--bg-float-hover);
  }
  .on.k-break :global(svg) {
    color: var(--pin-sequence);
  }
  .on.k-out :global(svg) {
    color: var(--pin-none);
  }
  .on.k-in :global(svg) {
    color: var(--pin-normal);
  }
  .on.k-skipped :global(svg),
  .on.k-done :global(svg) {
    color: var(--text-dim);
  }
</style>
