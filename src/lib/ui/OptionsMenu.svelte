<script lang="ts">
  // A panel's options: a filter button at the right end of its toolbar that
  // opens a popup. It stays open while options are changed; clicking
  // elsewhere or Escape closes it.
  import type { Snippet } from "svelte";
  import FilterIcon from "@lucide/svelte/icons/funnel";

  let { label, children }: { label: string; children: Snippet } = $props();

  let open = $state(false);
  let root: HTMLElement | undefined = $state();

  function outside(e: Event) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onclick={outside} onkeydown={(e) => e.key === "Escape" && open && (open = false)} />

<div class="menu-root options" bind:this={root}>
  <button class="options-button" onclick={() => (open = !open)} aria-expanded={open} aria-haspopup="true" aria-label={label} title={label}>
    <FilterIcon size={16} aria-hidden="true" />
  </button>
  {#if open}
    <div class="menu options-menu">
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .options {
    margin-left: auto;
    flex: none;
  }
  .options-button {
    display: flex;
    align-items: center;
    padding: var(--space-1) var(--space-2);
    color: var(--text-dim);
  }
  .options-button:hover {
    color: var(--text);
  }
  /* Open: a filled accent button, like the map's follow button when on. */
  .options-button[aria-expanded="true"],
  .options-button[aria-expanded="true"]:hover {
    color: var(--accent-text);
    background: var(--accent);
  }
  .options-menu {
    right: 0;
    min-width: 11rem;
  }
  .options-menu :global(.toggle) {
    color: var(--text);
    cursor: pointer;
  }
  .options-menu :global(.section) {
    margin: var(--space-2) var(--space-3) var(--space-1);
    color: var(--text-dim);
    font-size: var(--text-sm);
  }
</style>
