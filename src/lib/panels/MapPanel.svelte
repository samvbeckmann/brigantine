<script lang="ts">
  // The map half of the pack's layout: its map tabs and maps.
  import LayoutNode from "../pack/LayoutNode.svelte";
  import MapView from "../pack/MapView.svelte";
  import { pack } from "../pack/store.svelte";
  import { contains } from "../pack/layout";
  import PackLoading from "../pack/PackLoading.svelte";
  import SetupSteps from "../setup/SetupSteps.svelte";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();

  // A layout without maps (an items-only variant) still gets every map.
  const hasLayoutMaps = $derived(
    !!pack.view && !!pack.rootLayout && contains(pack.rootLayout, "maps", pack.view.layouts, pack.view.classes),
  );
</script>

<div class="panel">
  {#if !pack.view}
    {#if !pack.loading}<SetupSteps />{/if}
  {:else if hasLayoutMaps}
    <LayoutNode node={pack.rootLayout} mode="maps" />
  {:else if pack.view.maps.length}
    <MapView maps={pack.view.maps.map((m) => m.name)} />
  {:else}
    <p class="none">This pack variant has no maps.</p>
  {/if}
  <PackLoading />
</div>

<style>
  .panel {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .none {
    margin: auto;
    color: var(--text-dim);
  }
</style>
