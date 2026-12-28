<script lang="ts" generics="K extends string">
  // A table whose columns can be resized, hidden and moved (columns.svelte.ts).
  import type { Snippet } from "svelte";
  import type { ColumnDef, ColumnLayout } from "./columns.svelte";

  let {
    layout,
    available,
    head,
    sorted,
    children,
  }: {
    layout: ColumnLayout<K>;
    /** Which columns can be had here at all; every one by default. */
    available?: (key: K) => boolean;
    /** A column's heading, where it is more than its label. */
    head?: Snippet<[ColumnDef<K>]>;
    /** How the table is sorted by a column; leave out when it can't be. */
    sorted?: (key: K) => "ascending" | "descending" | "none";
    /** The rows, each ending in an empty cell for the space left over. */
    children: Snippet<[ColumnDef<K>[]]>;
  } = $props();

  const cols = $derived(layout.visible(available));
</script>

<div class="scroll">
  <table class="cols" style:min-width="{layout.total(available)}px">
    <colgroup>
      {#each cols as c (c.key)}<col style:width="{layout.width(c.key)}px" />{/each}
      <col />
    </colgroup>
    <thead>
      <tr>
        {#each cols as c (c.key)}
          <th aria-sort={sorted?.(c.key)}>
            {#if head}{@render head(c)}{:else}<span class="th-label">{c.label}</span>{/if}
            <span
              class="col-resize"
              role="separator"
              aria-orientation="vertical"
              aria-label="Resize {c.label}"
              title="Drag to resize; double-click to reset"
              onpointerdown={(e) => layout.startResize(e, c.key)}
              ondblclick={() => layout.resetWidth(c.key)}
            ></span>
          </th>
        {/each}
        <th aria-hidden="true"></th>
      </tr>
    </thead>
    <tbody>
      {@render children(cols)}
    </tbody>
  </table>
</div>

<style>
  .scroll {
    flex: 1;
    overflow: auto;
  }
</style>
