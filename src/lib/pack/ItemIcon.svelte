<script lang="ts">
  // One pack item: left click and right click change it, like PopTracker.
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

  function click(e: MouseEvent, button: "left" | "right") {
    e.preventDefault();
    if (index !== undefined) pack.clickItem(index, button);
    else if (luaIndex !== undefined) pack.clickLuaItem(luaIndex, button);
  }
</script>

{#if look}
  <button
    class="item"
    style:width="{width}px"
    style:height="{height}px"
    title={look.title}
    aria-label={look.title}
    onclick={(e) => click(e, "left")}
    oncontextmenu={(e) => click(e, "right")}
  >
    {#each look.layers as layer, i (i)}
      <img src={layer.src} alt="" style:filter={layer.filter || null} draggable="false" />
    {/each}
    {#if look.badge}<span class="badge">{look.badge}</span>{/if}
  </button>
{:else}
  <span class="item missing" style:width="{width}px" style:height="{height}px"></span>
{/if}

<style>
  .item {
    position: relative;
    display: inline-block;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    flex: none;
  }
  .item:hover {
    outline: 1px solid var(--accent);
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
    font-size: 0.7rem;
    font-weight: 700;
    line-height: 1.1;
    color: #fff;
    background: rgba(0, 0, 0, 0.7);
    border-radius: 2px;
  }
  /* Unknown codes are left blank: packs use them as spacers. */
  .missing {
    cursor: default;
  }
</style>
