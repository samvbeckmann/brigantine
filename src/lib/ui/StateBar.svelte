<script lang="ts">
  // Progress through a set of checks, by state: a thin rounded track, with
  // what is left first and what is done closing it. Under In Logic's counts
  // and the map popup's title.
  import { STATE_LABEL, type StateKind } from "./StateIcon.svelte";

  type BarKind = StateKind | "other";
  let { parts }: { parts: { k: BarKind; n: number }[] } = $props();

  const total = $derived(parts.reduce((sum, p) => sum + Math.max(0, p.n), 0));
  const segments = $derived(
    parts
      .filter((p) => p.n > 0)
      .map((p) => {
        const pct = (100 * p.n) / total;
        const label = p.k === "other" ? "not rated by the pack" : STATE_LABEL[p.k].toLowerCase();
        return { k: p.k, pct, title: `${p.n} ${label} (${Math.round(pct)}%)` };
      }),
  );
</script>

{#if segments.length}
  <div class="bar" role="img" aria-label={segments.map((g) => g.title).join(", ")}>
    {#each segments as g (g.k)}<span class={g.k} style:width="{g.pct}%" title={g.title}></span>{/each}
  </div>
{/if}

<style>
  .bar {
    display: flex;
    height: 4px;
    margin: 0 var(--space-3) var(--space-2);
    border-radius: 2px;
    overflow: hidden;
    background: var(--bg-field);
  }
  span {
    min-width: 1px;
    transition: width 500ms ease-out;
  }
  .in {
    background: var(--pin-normal);
  }
  .break {
    background: var(--pin-sequence);
  }
  .inspect {
    background: var(--pin-inspect);
  }
  .out {
    background: var(--pin-none);
  }
  .other {
    background: var(--bg-hover);
  }
  /* Skipped: the checked gray, dimmer, next to it. */
  .skipped {
    background: color-mix(in srgb, var(--pin-cleared) 60%, var(--bg-field));
  }
  .done {
    background: var(--pin-cleared);
  }
</style>
