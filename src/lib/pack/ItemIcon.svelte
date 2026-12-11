<script lang="ts">
  // One pack item, shown as the AP connection has set it. Items are not
  // clickable: everything they show comes from the multiworld.
  // Codes no JSON item provides may belong to an item made by pack Lua.
  import { pack } from "./store.svelte";
  import { applyMods, itemLook, type ItemLook } from "./images";

  let { code, width = 32, height = 32 }: { code: string; width?: number; height?: number } = $props();

  const index = $derived(pack.findItem(code));
  const luaIndex = $derived(index === undefined ? pack.findLuaItem(code) : undefined);
  const look = $derived.by((): ItemLook | null => {
    const v = pack.view;
    if (!v) return null;
    if (index !== undefined) {
      const l = itemLook(v.items[index], pack.items[index], (p) => pack.url(p), (c) => {
        const i = pack.findItem(c);
        return i === undefined ? undefined : { def: v.items[i], st: pack.items[i] };
      });
      const overlay = pack.badges[index];
      return overlay ? { ...l, badge: overlay } : l;
    }
    if (luaIndex !== undefined) {
      const li = pack.luaItems[luaIndex];
      if (!li) return null;
      return { layers: applyMods(li.img, li.img_mods, (p) => pack.url(p)), badge: li.badge, title: li.name };
    }
    return null;
  });
</script>

{#if look}
  <span
    class="item"
    role="img"
    style:width="{width}px"
    style:height="{height}px"
    title={look.title}
    aria-label={look.title}
  >
    {#each look.layers as layer, i (i)}
      <img src={layer.src} alt="" style:filter={layer.filter || null} draggable="false" />
    {/each}
    {#if look.badge}<span class="badge">{look.badge}</span>{/if}
  </span>
{:else}
  <span class="item" style:width="{width}px" style:height="{height}px"></span>
{/if}

<style>
  .item {
    position: relative;
    display: inline-block;
    flex: none;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    image-rendering: var(--pack-image-rendering, auto);
    pointer-events: none;
  }
  .badge {
    position: absolute;
    right: 0;
    bottom: 0;
    padding: 0 2px;
    font-size: var(--text-xs);
    font-weight: 700;
    line-height: 1.1;
    color: #fff;
    background: rgba(0, 0, 0, 0.7);
    border-radius: var(--radius-sm);
  }
</style>
