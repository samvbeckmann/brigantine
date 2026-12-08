<script lang="ts">
  // A pack map with its pins, coloured by the pack's logic like PopTracker.
  // Wheel zooms around the cursor, dragging pans, double-click refits.
  // Clicking a pin opens its sections; right-clicking marks the whole pin
  // done (or not done again).
  import ItemIcon from "./ItemIcon.svelte";
  import { pack, type IndexedPin } from "./store.svelte";
  import { Level, type Pin } from "./types";

  let { maps }: { maps: string[] } = $props();

  let chosen = $state(0);
  const mapName = $derived(maps[Math.min(chosen, maps.length - 1)]);
  const map = $derived(pack.view?.maps.find((m) => m.name === mapName));
  const pins = $derived((pack.pinsByMap.get(mapName) ?? []).filter((p) => pack.pinVisible(p.index)));

  // A pack script asked to show a tab: switch if it names one of our maps.
  $effect(() => {
    const h = pack.tabHint;
    if (!h) return;
    const i = maps.indexOf(h.name);
    if (i >= 0) chosen = i;
  });
  const src = $derived(pack.url(map?.img));
  const smooth = $derived(pack.view?.settings?.smooth_map_scaling !== false);

  let box: HTMLDivElement | undefined = $state();
  let natW = $state(0);
  let natH = $state(0);
  let k = $state(1);
  let tx = $state(0);
  let ty = $state(0);
  /** Until the user pans or zooms, the map refits when the panel resizes. */
  let fitted = true;

  function fit() {
    if (!box || !natW || !natH) return;
    const { clientWidth: w, clientHeight: h } = box;
    k = Math.min(w / natW, h / natH) || 1;
    tx = (w - natW * k) / 2;
    ty = (h - natH * k) / 2;
    fitted = true;
  }

  $effect(() => {
    if (!box) return;
    const ro = new ResizeObserver(() => {
      if (fitted) fit();
    });
    ro.observe(box);
    return () => ro.disconnect();
  });

  // A new map image: wait for its size, then fit.
  $effect(() => {
    void src;
    natW = natH = 0;
    popup = null;
  });

  function loaded(e: Event) {
    const img = e.target as HTMLImageElement;
    natW = img.naturalWidth;
    natH = img.naturalHeight;
    fit();
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    if (!box) return;
    const r = box.getBoundingClientRect();
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;
    const factor = Math.exp(-e.deltaY * 0.0015);
    const nk = Math.min(Math.max(k * factor, 0.05), 20);
    tx = mx - ((mx - tx) * nk) / k;
    ty = my - ((my - ty) * nk) / k;
    k = nk;
    fitted = false;
  }

  let drag: { x: number; y: number; tx: number; ty: number; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as Element).closest(".pin, .popup")) return;
    drag = { x: e.clientX, y: e.clientY, tx, ty, moved: false };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    // A release outside the window can go unreported: no button held
    // means the drag is over.
    if (e.buttons === 0) {
      drag = null;
      return;
    }
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
    tx = drag.tx + dx;
    ty = drag.ty + dy;
    if (drag.moved) fitted = false;
  }
  function up() {
    if (drag && !drag.moved) popup = null;
    drag = null;
  }

  // Pin geometry, in map pixels.
  function pinBox(p: Pin) {
    const size = p.size ?? map?.location_size ?? 16;
    const border = p.border_thickness ?? map?.location_border_thickness ?? 1;
    return { size, border, outer: size + 2 * border };
  }
  function shapeOf(p: Pin) {
    return p.shape ?? map?.location_shape ?? "rect";
  }

  // The open pin popup, placed in panel coordinates next to the pin.
  let popup: IndexedPin | null = $state(null);
  const popupPos = $derived.by(() => {
    if (!popup || !box) return null;
    const { outer } = pinBox(popup.pin);
    const x = tx + popup.pin.x * k + (outer * k) / 2 + 6;
    const y = ty + popup.pin.y * k - 10;
    const w = box.clientWidth;
    const h = box.clientHeight;
    const pw = 300;
    return { left: Math.max(4, Math.min(x, w - pw - 4)), top: Math.max(4, Math.min(y, h - 120)), maxHeight: h - 8 };
  });

  function chest(section: number, opened: boolean, e: MouseEvent) {
    e.preventDefault();
    const def = pack.view!.sections[section];
    const left = pack.sections[section];
    if (def.clear_as_group) pack.setSection(section, opened ? def.item_count : 0);
    else pack.setSection(section, opened ? left + 1 : left - 1);
  }

  /** CSS class for an accessibility level. */
  function levelClass(l: number): string {
    switch (l) {
      case Level.None:
        return "lvl-none";
      case Level.Partial:
        return "lvl-partial";
      case Level.Inspect:
        return "lvl-inspect";
      case Level.SequenceBreak:
        return "lvl-sequence";
      case Level.Cleared:
        return "lvl-cleared";
      default:
        return "lvl-normal";
    }
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") popup = null;
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="mapview">
  {#if maps.length > 1}
    <div class="switch" role="tablist">
      {#each maps as m, i (m)}
        <button role="tab" aria-selected={i === chosen} class:selected={i === chosen} onclick={() => (chosen = i)}>{m}</button>
      {/each}
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="viewport"
    bind:this={box}
    onwheel={wheel}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={() => (drag = null)}
    onlostpointercapture={() => (drag = null)}
    ondblclick={(e) => { if (!(e.target as Element).closest(".pin, .popup")) fit(); }}
  >
    {#if !map}
      <p class="empty">Map “{mapName}” is not in this pack.</p>
    {:else if !src}
      <p class="empty">Map “{mapName}” has no image.</p>
    {:else}
      <div class="layer" style:transform="translate({tx}px, {ty}px) scale({k})" class:pixelated={!smooth}>
        <img {src} alt={mapName} onload={loaded} onerror={() => (natW = natH = -1)} draggable="false" />
        {#if natW > 0}
          {#each pins as ip (ip.index)}
            {@const p = ip.pin}
            {@const g = pinBox(p)}
            <button
              class="pin shape-{shapeOf(p)} {levelClass(pack.pinLevel(ip.index))}"
              class:selected={popup?.index === ip.index}
              style:left="{p.x - g.outer / 2}px"
              style:top="{p.y - g.outer / 2}px"
              style:width="{g.outer}px"
              style:height="{g.outer}px"
              style:--border="{g.border}px"
              title="{pack.view?.locations[p.location].name} ({pack.pinRemaining(p)} left)"
              aria-label={pack.view?.locations[p.location].name}
              onclick={() => (popup = popup?.index === ip.index ? null : ip)}
              oncontextmenu={(e) => { e.preventDefault(); pack.togglePin(p); }}
            ><span class="fill"></span></button>
          {/each}
        {/if}
      </div>
      {#if natW < 0}<p class="empty">The image {map.img} is missing from the pack.</p>{/if}
    {/if}

    {#if popup && popupPos && pack.view}
      {@const loc = pack.view.locations[popup.pin.location]}
      <div class="popup" style:left="{popupPos.left}px" style:top="{popupPos.top}px" style:max-height="{popupPos.maxHeight}px">
        <div class="title">
          <strong>{loc.name}</strong>
          <button class="x" onclick={() => (popup = null)} aria-label="Close">✕</button>
        </div>
        {#each pack.pinSections(popup.pin) as { own, target: s } (own)}
          {@const def = pack.view.sections[s]}
          {@const left = pack.sections[s]}
          {@const shownName = pack.view.sections[own].name || def.name}
          <div class="section {levelClass(pack.levels.sections[own] ?? Level.Normal)}" class:done={pack.sectionDone(s)}>
            {#if shownName}
              <div class="sname">
                <span class="dot"></span>{shownName}
                {#if (pack.highlights[s] ?? 0) > 0}<span class="hint" title="Hinted">★</span>{/if}
              </div>
            {/if}
            <div class="chests">
              {#if def.item_count === 0}
                {#each def.hosted_item as code (code)}
                  <span class="hosted" title="Hosted item"><ItemIcon {code} width={24} height={24} /></span>
                {/each}
              {:else}
                {#each Array(def.item_count) as _, c (c)}
                  {@const opened = c >= left}
                  {@const img = pack.url(opened ? def.chest_opened_img : def.chest_unopened_img)}
                  <button
                    class="chest"
                    class:opened
                    title={opened ? "Checked (click to undo)" : "Not checked (click to check)"}
                    onclick={(e) => chest(s, opened, e)}
                    oncontextmenu={(e) => { e.preventDefault(); if (left < def.item_count) pack.setSection(s, left + 1); }}
                  >
                    {#if img}<img src={img} alt="" />{:else}<span class="glyph">{opened ? "✓" : "■"}</span>{/if}
                  </button>
                {/each}
              {/if}
            </div>
          </div>
        {/each}
        <button class="all" onclick={() => pack.togglePin(popup!.pin)}>
          {pack.pinStatus(popup.pin) === "cleared" ? "Mark all unchecked" : "Mark all checked"}
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .mapview {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
  }
  .switch {
    display: flex;
    gap: 2px;
    padding: 2px;
    background: var(--bg-bar);
  }
  .switch button {
    font: inherit;
    font-size: 0.78rem;
    color: var(--text-dim);
    background: none;
    border: 1px solid transparent;
    border-radius: 3px;
    cursor: pointer;
  }
  .switch button.selected {
    color: var(--text);
    border-color: var(--border);
  }
  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    cursor: grab;
    touch-action: none;
    background: #070a0e;
  }
  .viewport:active {
    cursor: grabbing;
  }
  .layer {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .layer > img {
    display: block;
    user-select: none;
  }
  .pixelated > img {
    image-rendering: pixelated;
  }
  .pin {
    position: absolute;
    padding: 0;
    border: none;
    cursor: pointer;
    background: var(--pin-border);
  }
  .pin .fill {
    position: absolute;
    inset: var(--border);
    background: var(--pin-color);
  }
  .lvl-normal {
    --pin-color: var(--pin-normal);
  }
  .lvl-none {
    --pin-color: var(--pin-none);
  }
  .lvl-partial {
    --pin-color: var(--pin-partial);
  }
  .lvl-inspect {
    --pin-color: var(--pin-inspect);
  }
  .lvl-sequence {
    --pin-color: var(--pin-sequence);
  }
  .lvl-cleared {
    --pin-color: var(--pin-cleared);
  }
  .pin:hover,
  .pin.selected {
    --pin-border: #fff;
    z-index: 1;
  }
  .shape-diamond,
  .shape-diamond .fill {
    clip-path: polygon(50% 0, 100% 50%, 50% 100%, 0 50%);
  }
  .shape-trapezoid,
  .shape-trapezoid .fill {
    clip-path: polygon(25% 0, 75% 0, 100% 100%, 0 100%);
  }
  .shape-triangle,
  .shape-triangle .fill {
    clip-path: polygon(50% 0, 100% 100%, 0 100%);
  }
  .shape-concave_kite,
  .shape-concave_kite .fill {
    clip-path: polygon(50% 0, 100% 100%, 50% 70%, 0 100%);
  }
  .empty {
    position: absolute;
    inset: 0;
    margin: auto;
    height: fit-content;
    text-align: center;
    color: var(--text-dim);
  }
  .popup {
    position: absolute;
    z-index: 10;
    width: 300px;
    overflow: auto;
    padding: 0.4rem;
    font-size: 0.82rem;
    cursor: default;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.5);
  }
  .title {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 0.3rem;
  }
  .x {
    background: none;
    border: none;
    color: var(--text-dim);
    cursor: pointer;
  }
  .section {
    padding: 0.2rem 0;
    border-top: 1px solid var(--border);
  }
  .sname {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--pin-color);
  }
  .hint {
    color: var(--pin-partial);
  }
  .section.done .sname {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  .section.done .dot {
    background: var(--pin-cleared);
  }
  .chests {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin-top: 2px;
  }
  .chest {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--bg-bar);
    cursor: pointer;
  }
  .chest img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .chest .glyph {
    color: var(--text);
  }
  .chest.opened .glyph {
    color: var(--text-dim);
  }
  .all {
    margin-top: 0.4rem;
    width: 100%;
    font: inherit;
    color: var(--text);
    background: var(--bg-bar);
    border: 1px solid var(--border);
    border-radius: 4px;
    cursor: pointer;
  }
</style>
