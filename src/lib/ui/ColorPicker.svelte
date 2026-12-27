<script lang="ts">
  // The colors a player can pick from. Colors others have carry the first
  // letter of their name; they can still be picked.
  import Check from "@lucide/svelte/icons/check";
  import { CHOICES } from "../relay/colors.svelte";

  let {
    color,
    taken,
    onpick,
  }: {
    color: string;
    /** Who else has each color. */
    taken: Record<string, string>;
    onpick: (color: string) => void;
  } = $props();
  const id = $props.id();
</script>

<div role="group" aria-labelledby={id}>
  <div class="label" {id}>Color</div>
  <div class="grid">
    {#each CHOICES as c (c.color)}
      {@const by = taken[c.color]}
      <button
        class="swatch"
        aria-pressed={color === c.color}
        aria-label={by ? `${c.name}, ${by} has it` : c.name}
        title={by ? `${c.name} (${by} has it)` : c.name}
        style:--dot={c.color}
        onclick={() => onpick(c.color)}>{#if color === c.color}<Check size={14} strokeWidth={3} aria-hidden="true" />{:else if by}<span aria-hidden="true">{[...by][0]}</span>{/if}</button
      >
    {/each}
  </div>
</div>

<style>
  .label {
    margin-bottom: var(--space-2);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    gap: 6px;
  }
  .swatch {
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 1;
    min-width: 0;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: var(--dot);
    color: #0a0a0b;
    font-size: var(--text-sm);
    font-weight: 700;
    line-height: 1;
  }
  .swatch:hover {
    background: color-mix(in srgb, var(--dot), white 18%);
  }
  .swatch[aria-pressed="true"] {
    box-shadow:
      0 0 0 2px var(--bg-float),
      0 0 0 3.5px var(--text);
  }
  .swatch:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
