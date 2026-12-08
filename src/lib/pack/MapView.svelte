<script lang="ts">
  // A pack map with its pins, coloured by the pack's logic like PopTracker.
  // Wheel zooms around the cursor, dragging pans, double-click refits.
  // Clicking a pin opens its sections. What is checked comes from the AP
  // connection only; nothing here marks locations by hand.
  import { pack, type IndexedPin } from "./store.svelte";
  import { packClient } from "./client";
  import { ap } from "../ap/store.svelte";
  import { apClient } from "../ap/client";
  import { Highlight, Level, type Pin, type SectionLocations } from "./types";
  import { ut } from "../ut/store.svelte";
  import Explain from "../ut/Explain.svelte";
  import PackExplain from "./PackExplain.svelte";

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
    // Over the popup the wheel scrolls the popup, not the map.
    if ((e.target as Element).closest(".popup")) return;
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
  /** The popup's rendered height, so it can be moved up to stay on screen. */
  let popupH = $state(0);
  let boxW = $state(0);
  let boxH = $state(0);
  const popupPos = $derived.by(() => {
    if (!popup || !box) return null;
    const { outer } = pinBox(popup.pin);
    const x = tx + popup.pin.x * k + (outer * k) / 2 + 6;
    const y = ty + popup.pin.y * k - 10;
    const pw = 300;
    const maxHeight = boxH - 8;
    const h = Math.min(popupH, maxHeight);
    return {
      left: Math.max(4, Math.min(x, boxW - pw - 4)),
      top: Math.max(4, Math.min(y, boxH - h - 4)),
      maxHeight,
    };
  });

  // The tracked slot's AP locations behind the open popup's sections, for
  // hinting them.
  let popupLocs: SectionLocations | null = $state(null);
  let hintNote: string | null = $state(null);
  $effect(() => {
    const p = popup;
    void pack.sections; // fetch again when checks come in
    if (!p || !pack.bound) return;
    let stale = false;
    packClient.sectionLocations([...new Set(p.pin.sections)]).then(
      (r) => {
        if (!stale) popupLocs = r;
      },
      () => {},
    );
    return () => (stale = true);
  });
  const hintSlot = $derived.by(() => {
    const id = (popupLocs as SectionLocations | null)?.slot;
    return id == null ? null : (ap.connected.find((s) => s.id === id) ?? null);
  });
  /** What a hint costs the tracked slot, as the server works it out. */
  const hintCost = $derived.by(() => {
    const pct = ap.room?.hint_cost ?? 0;
    if (!hintSlot || pct <= 0) return 0;
    return Math.max(1, Math.floor((pct * hintSlot.total) / 100));
  });
  /** Whether Universal Tracker has results for the tracked slot. */
  const utTracking = $derived(!!hintSlot && !!ut.slots[String(hintSlot.id)]?.ok);
  let openLoc: number | null = $state(null);
  /** Opens a check's details (why it is or is not in logic, and Hint), or
   *  closes them when already open. */
  function toggle(id: number) {
    openLoc = openLoc === id ? null : id;
  }

  // A new popup starts clean; the old one's locations, note and open
  // explanation do not carry over.
  $effect.pre(() => {
    void popup;
    popupLocs = null;
    hintNote = null;
    openLoc = null;
  });

  const unchecked = (section: number) => ((popupLocs as SectionLocations | null)?.sections[String(section)] ?? []).filter((l) => !l.checked);

  async function hint(name: string) {
    if (!hintSlot) return;
    try {
      await apClient.say(hintSlot.id, `!hint_location ${name}`);
      hintNote = `Asked for a hint on ${name}. It appears in the Hints panel.`;
    } catch (e) {
      hintNote = String(e);
    }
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

  // PopTracker's default map colours (src/ui/mapwidget.cpp), indexed by the
  // pin state mask from pack.pinState: 1 reachable, 2 unreachable,
  // 4 glitched, 8 inspectable.
  const STATE_COLORS = [
    "#3f3f3f", "#20ff20", "#cf1010", "#ff9f20", "#ffff20", "#aff920", "#ef5500", "#ff9f20",
    "#3040ff", "#20ffff", "#c010ff", "#ff9f20", "#20d0d0", "#ff9f20", "#20d0d0", "#ff9f20",
  ];
  // Split squares: which state colour each triangle takes (top, left,
  // bottom, right), as PopTracker's triangleValues.
  const TRIANGLES: [number, number, number, number][] = [
    [0, 0, 0, 0], [1, 1, 1, 1], [2, 2, 2, 2], [2, 2, 1, 1],
    [4, 4, 4, 4], [4, 4, 1, 1], [2, 2, 4, 4], [4, 2, 1, 1],
    [8, 8, 8, 8], [8, 8, 1, 1], [2, 2, 8, 8], [8, 2, 1, 1],
    [4, 4, 8, 8], [4, 8, 1, 1], [4, 2, 8, 8], [4, 2, 1, 8],
  ];

  /** The pin's fill: one colour, or four triangles when split. */
  function pinFill(state: number): string {
    if (!pack.splitPins) return STATE_COLORS[state] ?? "#000";
    const [t, l, b, r] = TRIANGLES[state].map((v) => STATE_COLORS[v]);
    if (t === l && l === b && b === r) return t;
    return `conic-gradient(from -45deg, ${t} 0 25%, ${r} 0 50%, ${b} 0 75%, ${l} 0)`;
  }

  // PopTracker's hint glow colours (MapWidget::HighlightColors).
  const HIGHLIGHT: Record<number, { color: string; label: string }> = {
    [Highlight.Avoid]: { color: "rgba(255, 0, 0, 0.8)", label: "Hinted: avoid" },
    [Highlight.NoPriority]: { color: "rgba(106, 127, 248, 0.8)", label: "Hinted: no priority" },
    [Highlight.Unspecified]: { color: "rgba(255, 255, 255, 0.73)", label: "Hinted" },
    [Highlight.Priority]: { color: "rgba(255, 215, 0, 0.8)", label: "Hinted: priority" },
  };

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") popup = null;
  }
</script>

{#snippet details(l: { id: number; name: string }, s: number)}
  <div class="details">
    {#if hintSlot && (pack.highlights[s] ?? 0) === Highlight.None}
      <button
        class="ask"
        title={hintCost > hintSlot.hint_points
          ? `A hint costs ${hintCost} points; ${hintSlot.name} has ${hintSlot.hint_points}.`
          : `Send !hint_location ${l.name} as ${hintSlot.name}. ${hintCost ? `Costs ${hintCost} of your ${hintSlot.hint_points} hint points.` : "Hints are free on this server."}`}
        disabled={hintCost > hintSlot.hint_points}
        onclick={() => hint(l.name)}
      >Hint{hintCost ? ` (${hintCost} points)` : ""}</button>
    {/if}
    <!-- Explain with whatever colours the pins: UT, or the pack's rules. -->
    {#if pack.logic?.active === "ut" && hintSlot && utTracking}
      <Explain slot={hintSlot.id} location={l.id} />
    {:else}
      <PackExplain section={s} />
    {/if}
  </div>
{/snippet}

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
    bind:clientWidth={boxW}
    bind:clientHeight={boxH}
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
              class="pin shape-{shapeOf(p)}"
              class:selected={popup?.index === ip.index}
              style:left="{p.x - g.outer / 2}px"
              style:top="{p.y - g.outer / 2}px"
              style:width="{g.outer}px"
              style:height="{g.outer}px"
              style:--border="{g.border}px"
              style:--fill={pinFill(pack.pinState(p))}
              style:--glow={HIGHLIGHT[pack.pinHighlight(p)]?.color ?? null}
              class:glow={!!HIGHLIGHT[pack.pinHighlight(p)]}
              title="{pack.view?.locations[p.location].name} ({pack.pinRemaining(p)} left)"
              aria-label={pack.view?.locations[p.location].name}
              onclick={() => (popup = popup?.index === ip.index ? null : ip)}
            ><span class="shape"><span class="fill"></span></span></button>
          {/each}
        {/if}
      </div>
      {#if natW > 0}
        <!-- Badges in screen space, so they stay readable at any zoom. -->
        <div class="overlay" aria-hidden="true">
          {#each pins as ip (ip.index)}
            {@const p = ip.pin}
            {@const n = pack.showCounts ? pack.pinRemaining(p) : 0}
            {#if n > 1}
              {@const g = pinBox(p)}
              <div class="badges" style:left="{tx + (p.x + g.outer / 2) * k}px" style:top="{ty + (p.y - g.outer / 2) * k}px">
                <span class="count">{n}</span>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
      {#if natW < 0}<p class="empty">The image {map.img} is missing from the pack.</p>{/if}
    {/if}

    {#if popup && popupPos && pack.view}
      {@const loc = pack.view.locations[popup.pin.location]}
      <div class="popup" bind:offsetHeight={popupH} style:left="{popupPos.left}px" style:top="{popupPos.top}px" style:max-height="{popupPos.maxHeight}px">
        <div class="title">
          <strong>{loc.name}</strong>
          <button class="x" onclick={() => (popup = null)} aria-label="Close">✕</button>
        </div>
        {#each pack.pinSections(popup.pin) as { own, target: s } (own)}
          {@const def = pack.view.sections[s]}
          {@const left = pack.sections[s]}
          {@const shownName = pack.view.sections[own].name || def.name || loc.name}
          {@const done = pack.sectionDone(s)}
          {@const locs = hintSlot && !done ? unchecked(s) : []}
          {@const one = locs.length === 1 ? locs[0] : null}
          <div class="section {levelClass(pack.levels.sections[own] ?? Level.Normal)}" class:done>
            {#snippet label()}
              <span class="dot"></span><span class="name">{shownName}</span>
              {#if def.item_count > 1 && !done}<span class="left">{left}/{def.item_count} left</span>{/if}
              {#if HIGHLIGHT[pack.highlights[s] ?? 0]}
                {@const hl = HIGHLIGHT[pack.highlights[s]]}
                <span class="hint" style:color={hl.color} title={hl.label}>★</span>
              {/if}
            {/snippet}
            {#if one}
              <button class="sname open" aria-expanded={openLoc === one.id} onclick={() => toggle(one.id)}>{@render label()}</button>
              {#if openLoc === one.id}{@render details(one, s)}{/if}
            {:else}
              <div class="sname">{@render label()}</div>
              {#each locs as l (l.id)}
                <button class="lname" aria-expanded={openLoc === l.id} onclick={() => toggle(l.id)}>{l.name}</button>
                {#if openLoc === l.id}{@render details(l, s)}{/if}
              {/each}
            {/if}
          </div>
        {/each}
        {#if hintNote}<p class="note">{hintNote}</p>{/if}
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
  .overlay {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
  }
  .badges {
    position: absolute;
    display: flex;
    gap: 1px;
    transform: translate(-40%, -60%);
    font-size: 10px;
    line-height: 1;
    font-weight: 700;
  }
  .badges .count {
    color: #fff;
    background: rgba(0, 0, 0, 0.75);
    border-radius: 6px;
    padding: 1px 3px;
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
  /* Pins: the button stays unclipped so the hint glow can show around
     the shape; .shape draws the border, .fill the state colours. */
  .pin {
    position: absolute;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    --pin-border: #000;
  }
  .pin.glow {
    filter: drop-shadow(0 0 calc(var(--border) * 3) var(--glow)) drop-shadow(0 0 calc(var(--border) * 2) var(--glow))
      drop-shadow(0 0 var(--border) var(--glow));
  }
  .pin .shape {
    position: absolute;
    inset: 0;
    background: var(--pin-border);
  }
  .pin .fill {
    position: absolute;
    inset: var(--border);
    background: var(--fill);
  }
  .pin:hover,
  .pin.selected {
    --pin-border: #fff;
    z-index: 1;
  }
  .shape-diamond .shape,
  .shape-diamond .fill {
    clip-path: polygon(50% 0, 100% 50%, 50% 100%, 0 50%);
  }
  .shape-trapezoid .shape,
  .shape-trapezoid .fill {
    clip-path: polygon(25% 0, 75% 0, 100% 100%, 0 100%);
  }
  .shape-triangle .shape,
  .shape-triangle .fill {
    clip-path: polygon(50% 0, 100% 100%, 0 100%);
  }
  .shape-concave_kite .shape,
  .shape-concave_kite .fill {
    clip-path: polygon(50% 0, 100% 100%, 50% 70%, 0 100%);
  }
  /* Section dots in the popup, in the same colours as PopTracker's map. */
  .lvl-normal {
    --pin-color: #20ff20;
  }
  .lvl-none {
    --pin-color: #cf1010;
  }
  .lvl-partial,
  .lvl-sequence {
    --pin-color: #ffff20;
  }
  .lvl-inspect {
    --pin-color: #3040ff;
  }
  .lvl-cleared {
    --pin-color: #3f3f3f;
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
    box-sizing: border-box;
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
    width: 100%;
    padding: 0;
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
  }
  .name {
    min-width: 0;
  }
  button.sname,
  .lname {
    cursor: pointer;
    border-radius: 3px;
  }
  button.sname:hover,
  .lname:hover,
  button[aria-expanded="true"] {
    background: var(--bg-hover);
  }
  .details {
    margin: 0.2rem 0 0.3rem 0.9rem;
  }
  .dot {
    display: inline-block;
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--pin-color);
  }
  .hint {
    text-shadow: 0 0 2px #000;
  }
  .left {
    margin-left: auto;
    font-size: 0.72rem;
    color: var(--text-dim);
  }
  .section.done .sname {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  .section.done .dot {
    background: #3f3f3f;
  }
  /* One check of a section that holds several, indented under it. */
  .lname {
    display: block;
    width: calc(100% - 0.9rem);
    margin-left: 0.9rem;
    padding: 0.05rem 0.2rem;
    font: inherit;
    font-size: 0.78rem;
    color: var(--text);
    text-align: left;
    background: none;
    border: none;
  }
  .ask {
    display: block;
    margin-bottom: 0.25rem;
    font: inherit;
    font-size: 0.75rem;
    color: var(--text-dim);
    background: none;
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 0.4rem;
    cursor: pointer;
    text-align: left;
  }
  .ask:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-hover);
  }
  .ask:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .note {
    margin: 0.4rem 0 0;
    font-size: 0.75rem;
    color: var(--text-dim);
  }
</style>
