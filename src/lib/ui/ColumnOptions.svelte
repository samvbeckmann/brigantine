<script lang="ts" generics="K extends string">
  // The "Columns" part of a table's options popup: show or hide each column
  // and move it earlier or later.
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import type { ColumnLayout } from "./columns.svelte";

  let { layout }: { layout: ColumnLayout<K> } = $props();
</script>

<p class="section">Columns</p>
{#each layout.order as key, i (key)}
  {@const shown = !layout.hidden.includes(key)}
  <div class="col-row">
    <label class="toggle">
      <input type="checkbox" checked={shown} disabled={shown && layout.hidden.length >= layout.defs.length - 1} onchange={() => layout.toggle(key)} />
      {layout.def(key).label}
    </label>
    <button class="move" onclick={() => layout.move(key, -1)} disabled={i === 0} aria-label="Move {layout.def(key).label} earlier" title="Move earlier"><ChevronUp size={14} /></button>
    <button class="move" onclick={() => layout.move(key, 1)} disabled={i === layout.order.length - 1} aria-label="Move {layout.def(key).label} later" title="Move later"><ChevronDown size={14} /></button>
  </div>
{/each}
<button role="menuitem" class="reset" onclick={() => layout.reset()}>Reset columns</button>

<style>
  .col-row {
    display: flex;
    align-items: center;
  }
  .col-row .toggle {
    flex: 1;
  }
  .move {
    display: flex;
    padding: 2px;
    border: none;
    background: none;
    color: var(--text-dim);
  }
  .move:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-hover);
  }
  .move:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .reset {
    margin-top: var(--space-2);
  }
</style>
