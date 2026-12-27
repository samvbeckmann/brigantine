<script lang="ts">
  // The item half of the pack's layout. Filled in from the AP connection.
  import LayoutNode from "../pack/LayoutNode.svelte";
  import { pack } from "../pack/store.svelte";
  import PackLoading from "../pack/PackLoading.svelte";
  import PackEmpty from "./PackEmpty.svelte";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();
  const crisp = $derived(pack.view?.settings?.smooth_scaling !== true);
</script>

<div class="outer">
  <div class="panel" style:--pack-image-rendering={crisp ? "pixelated" : "auto"}>
    {#if !pack.view}
      <PackEmpty />
    {:else if pack.rootLayout}
      <LayoutNode node={pack.rootLayout} mode="items" />
    {:else}
      <p class="none">This pack has no tracker layout.</p>
    {/if}
  </div>
  <PackLoading />
</div>

<style>
  .outer {
    position: relative;
    height: 100%;
  }
  .panel {
    height: 100%;
    overflow: auto;
    padding: var(--space-1);
  }
  .none {
    color: var(--text-dim);
  }
</style>
