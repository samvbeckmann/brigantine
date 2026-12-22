<script lang="ts">
  // Renders one node of a PopTracker layout, recursively. In "items" mode
  // only subtrees with items are drawn, in "maps" mode only those with maps.
  import Self from "./LayoutNode.svelte";
  import ItemIcon from "./ItemIcon.svelte";
  import MapView from "./MapView.svelte";
  import { pack } from "./store.svelte";
  import { children, contains, resolve, type Mode } from "./layout";
  import { cssColor, cssMargin, gap, pxSize } from "./images";
  import type { LayoutNode } from "./types";

  let { node, mode, depth = 0 }: { node: unknown; mode: Mode; depth?: number } = $props();

  const layouts = $derived(pack.view?.layouts ?? {});
  const classes = $derived(pack.view?.classes ?? {});
  const n = $derived(depth > 40 ? null : resolve(node, classes));
  const keep = (c: unknown) => contains(c, mode, layouts, classes);
  const kids = $derived(n ? children(n).filter(keep) : []);

  const vertical = $derived(n?.orientation === "vertical");
  const margin = $derived(mode === "items" ? cssMargin(n?.margin) : null);
  const background = $derived(mode === "items" ? cssColor(n?.background) : null);
  const [iw, ih] = $derived.by(() => {
    const [w, h] = pxSize(n?.item_size);
    return [typeof n?.item_width === "number" ? n.item_width : w, typeof n?.item_height === "number" ? n.item_height : h];
  });
  const [gx, gy] = $derived(gap(n?.item_margin, [2, 2]));
  const align = $derived(
    ({ left: "flex-start", right: "flex-end", center: "center", stretch: "stretch" } as Record<string, string>)[String(n?.h_alignment)] ?? null,
  );

  // Tabbed nodes: the visible tabs and the selected one.
  const tabs = $derived.by(() => {
    if (n?.type !== "tabbed" || !Array.isArray(n.tabs)) return [];
    return (n.tabs as { title?: string; icon?: string; content?: unknown }[]).filter((t) => keep(t?.content));
  });
  let active = $state(0);
  const current = $derived(tabs[Math.min(active, tabs.length - 1)]);

  /** Whether a layout subtree has a tab with this title. */
  function hasTab(v: unknown, name: string): boolean {
    if (Array.isArray(v)) return v.some((x) => hasTab(x, name));
    if (!v || typeof v !== "object") return false;
    const o = v as Record<string, unknown>;
    if (Array.isArray(o.tabs) && o.tabs.some((t) => (t as { title?: unknown })?.title === name)) return true;
    return Object.values(o).some((x) => hasTab(x, name));
  }

  // A pack script asked to show a tab (Tracker:UiHint "ActivateTab"):
  // select it here, or the tab leading to it.
  $effect(() => {
    const h = pack.tabHint;
    if (!h || !tabs.length) return;
    const i = tabs.findIndex((t) => t.title === h.name);
    const j = i >= 0 ? i : tabs.findIndex((t) => hasTab(t.content, h.name));
    if (j >= 0) active = j;
  });

  const dockSide = (c: unknown): string => {
    const d = resolve(c, classes)?.dock;
    return typeof d === "string" && ["left", "right", "top", "bottom"].includes(d) ? d : "top";
  };
</script>

{#snippet dock(list: unknown[], i: number)}
  {#if i >= list.length - 1}
    <div class="fill"><Self node={list[i]} {mode} depth={depth + 1} /></div>
  {:else}
    <div class="dock dock-{dockSide(list[i])}">
      <div class="docked"><Self node={list[i]} {mode} depth={depth + 1} /></div>
      <div class="fill">{@render dock(list, i + 1)}</div>
    </div>
  {/if}
{/snippet}

{#if n}
  {#if n.type === "layout"}
    <Self node={layouts[String(n.key)]} {mode} depth={depth + 1} />
  {:else if n.type === "dock"}
    {#if kids.length}
      <div class="node" class:maps={mode === "maps"} style:margin style:background>{@render dock(kids, 0)}</div>
    {/if}
  {:else if n.type === "tabbed"}
    {#if tabs.length}
      <div class="node tabbed" class:maps={mode === "maps"} style:margin style:background>
        {#if tabs.length > 1}
          <div class="tabs" role="tablist">
            {#each tabs as t, i (i)}
              <button role="tab" aria-selected={t === current} class:selected={t === current} onclick={() => (active = i)}>
                {#if t.icon && pack.url(t.icon)}<img src={pack.url(t.icon)} alt="" />{/if}{t.title ?? `Tab ${i + 1}`}
              </button>
            {/each}
          </div>
        {/if}
        {#key current}
          <div class="fill"><Self node={current?.content} {mode} depth={depth + 1} /></div>
        {/key}
      </div>
    {/if}
  {:else if n.type === "itemgrid"}
    <div class="grid" style:margin style:background style:gap="{gy}px" style:align-self={align}>
      {#each Array.isArray(n.rows) ? (n.rows as unknown[][]) : [] as row, r (r)}
        <div class="row" style:gap="{gx}px">
          {#each row as code, c (c)}
            {#if typeof code === "string" && code !== ""}
              <ItemIcon {code} width={iw} height={ih} />
            {:else}
              <span style:width="{iw}px" style:height="{ih}px"></span>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
  {:else if n.type === "item"}
    <div style:margin style:align-self={align}><ItemIcon code={String(n.item ?? "")} width={iw} height={ih} /></div>
  {:else if n.type === "map"}
    {#if mode === "maps"}
      <MapView maps={Array.isArray(n.maps) ? (n.maps as string[]) : (pack.view?.maps.map((m) => m.name) ?? [])} />
    {/if}
  {:else if n.type === "text"}
    <div class="text" style:margin>{String(n.text ?? "")}</div>
  {:else if n.type === "canvas"}
    <div class="canvas" style:width="{Number(n.width) || 0}px" style:height="{Number(n.height) || 0}px" style:margin style:background>
      {#each kids as c, i (i)}
        {@const cn = resolve(c, classes) as LayoutNode}
        <div class="abs" style:left="{Number(cn.canvas_left) || 0}px" style:top="{Number(cn.canvas_top) || 0}px">
          <Self node={c} {mode} depth={depth + 1} />
        </div>
      {/each}
    </div>
  {:else if n.type === "recentpins"}
    <!-- Not shown in Brigantine. -->
  {:else if kids.length}
    <!-- container, group, array and anything unknown: stack the children. -->
    <div class="node stack" class:vertical={vertical || n.type !== "array"} class:maps={mode === "maps"} style:margin style:background>
      {#if n.type === "group" && mode === "items" && n.header}
        <div class="header" style:background={cssColor(n.header_background)}>{String(n.header)}</div>
      {/if}
      {#each kids as c, i (i)}
        <Self node={c} {mode} depth={depth + 1} />
      {/each}
    </div>
  {/if}
{/if}

<style>
  .node {
    display: flex;
    min-width: 0;
    min-height: 0;
  }
  .node.maps {
    flex: 1;
    height: 100%;
  }
  .stack {
    flex-direction: row;
    gap: 4px;
  }
  .stack.vertical {
    flex-direction: column;
  }
  .header {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-dim);
    padding: var(--space-1) var(--space-1);
    border-bottom: 1px solid var(--border);
  }
  .dock {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    gap: 4px;
  }
  .dock-left {
    flex-direction: row;
  }
  .dock-right {
    flex-direction: row-reverse;
  }
  .dock-top {
    flex-direction: column;
  }
  .dock-bottom {
    flex-direction: column-reverse;
  }
  .docked {
    display: flex;
    flex-direction: column;
    flex: none;
  }
  .fill {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .tabbed {
    flex-direction: column;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px var(--space-2) var(--space-2);
  }
  .tabs button {
    display: flex;
    align-items: center;
    gap: 3px;
    font: inherit;
    font-size: var(--text-sm);
    color: var(--text-dim);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius);
    padding: 2px 8px;
    cursor: pointer;
  }
  .tabs button:hover {
    color: var(--text);
    background: var(--bg-hover);
  }
  /* The map shown: accent text on a filled pill. */
  .tabs button.selected {
    color: var(--accent);
    background: var(--bg-selected);
  }
  .tabs img {
    height: 16px;
  }
  .grid {
    display: flex;
    flex-direction: column;
    padding: 2px;
  }
  .row {
    display: flex;
  }
  .text {
    font-size: var(--text-sm);
  }
  .canvas {
    position: relative;
    flex: none;
  }
  .abs {
    position: absolute;
  }
</style>
