<script lang="ts">
  // A pack map with its pins, colored by the pack's logic like PopTracker.
  // Wheel zooms around the cursor, dragging pans, double-click refits.
  // Clicking a pin opens its sections. What is checked comes from the AP
  // connection only; nothing here marks locations by hand.
  import { prefs } from "../prefs.svelte";
  import X from "@lucide/svelte/icons/x";
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import { pack, type IndexedPin } from "./store.svelte";
  import { packClient } from "./client";
  import { ap } from "../ap/store.svelte";
  import { Highlight, Level, type Pin, type SectionLocations } from "./types";
  import { ut } from "../ut/store.svelte";
  import { utClient } from "../ut/client";
  import type { PositionPoint } from "../ut/types";
  import Explain from "../ut/Explain.svelte";
  import HintNote from "../ap/HintNote.svelte";
  import AskHint from "../ap/AskHint.svelte";
  import StateIcon, { type StateKind } from "../ui/StateIcon.svelte";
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

  // Where the player is, for worlds that publish it (UT's tracker_world
  // position icon). The world places it per map, by the map's index in the
  // pack, like UT; asked again whenever the position changes.
  const mapIndex = $derived(pack.view?.maps.findIndex((m) => m.name === mapName) ?? -1);
  let here: PositionPoint[] = $state([]);
  $effect(() => {
    const slot = pack.bound;
    const seq = slot == null ? undefined : ut.positions[String(slot)];
    const i = mapIndex;
    if (slot == null || seq === undefined || i < 0) {
      here = [];
      return;
    }
    let stale = false;
    utClient.position(slot, i).then(
      (pts) => {
        if (!stale) here = pts;
      },
      () => {
        if (!stale) here = [];
      },
    );
    return () => (stale = true);
  });
  // The world names an icon too, but every game gets the same marker so
  // it reads the same everywhere and never depends on the pack's images.
  const hereSize = $derived(Math.max((map?.location_size ?? 16) * 1.6, 26));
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
  /** Where a hint dot and count badge sit on each pin shape, as a fraction of its box: the
   *  upper-right corner, or the point of the outline nearest it. */
  const CORNER: Record<string, [number, number]> = {
    rect: [1, 0],
    trapezoid: [0.75, 0],
    diamond: [0.75, 0.25],
    triangle: [0.75, 0.5],
  };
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
    const left = Math.max(4, Math.min(x, boxW - pw - 4));
    const top = Math.max(4, Math.min(y, boxH - h - 4));
    // Where the pin is, seen from the popup, so it grows out of the pin.
    const origin = `${tx + popup.pin.x * k - left}px ${ty + popup.pin.y * k - top}px`;
    return { left, top, maxHeight, origin };
  });

  // The tracked slot's AP locations behind the open popup's sections, for
  // hinting them.
  let popupLocs: SectionLocations | null = $state(null);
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
  /** Whether Universal Tracker has results for the tracked slot. */
  const utTracking = $derived(!!hintSlot && !!ut.slots[String(hintSlot.id)]?.ok);
  let openLoc: number | null = $state(null);
  /** Opens a check's details (why it is or is not in logic, and Hint), or
   *  closes them when already open. */
  function toggle(id: number) {
    openLoc = openLoc === id ? null : id;
  }
  /** Whether a check's details would show anything: its hint, why it is not
   *  in logic, or the button to ask for a hint. Checks with nothing to show
   *  are not clickable. */
  function hasDetails(id: number, s: number): boolean {
    const hinted = !!hintSlot && !!ap.hints[hintSlot.id]?.some((x) => x.finding_me && x.location_id === id);
    return (
      hinted ||
      (pack.levels.sections[s] ?? Level.Normal) !== Level.Normal ||
      (!!hintSlot && (pack.highlights[s] ?? 0) === Highlight.None && prefs.askHints)
    );
  }

  // A new popup starts clean; the old one's locations and open
  // explanation do not carry over.
  $effect.pre(() => {
    void popup;
    popupLocs = null;
    openLoc = null;
  });

  const unchecked = (section: number) => ((popupLocs as SectionLocations | null)?.sections[String(section)] ?? []).filter((l) => !l.checked);


  /** CSS class for an accessibility level. */
  /** A section's level as the In Logic panel's state icons. */
  function levelKind(l: number): StateKind {
    if (l === Level.Cleared) return "done";
    if (l >= Level.Normal) return "in";
    if (l === Level.SequenceBreak || l === Level.Partial) return "break";
    if (l === Level.Inspect) return "inspect";
    return "out";
  }
  const STATE_LABEL: Record<StateKind, string> = {
    in: "In logic",
    break: "Sequence break",
    out: "Out of logic",
    inspect: "Can be looked at",
    done: "Checked",
  };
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

  // PopTracker's default map colors (src/ui/mapwidget.cpp), indexed by the
  // pin state mask from pack.pinState: 1 reachable, 2 unreachable,
  // 4 glitched, 8 inspectable.
  const STATE_COLORS = [
    "var(--pin-cleared)", "var(--pin-normal)", "var(--pin-none)", "var(--pin-partial)",
    "var(--pin-sequence)", "var(--pin-mix-normal-sequence)", "var(--pin-mix-none-sequence)", "var(--pin-partial)",
    "var(--pin-inspect)", "var(--pin-mix-normal-inspect)", "var(--pin-mix-none-inspect)", "var(--pin-partial)",
    "var(--pin-mix-sequence-inspect)", "var(--pin-partial)", "var(--pin-mix-sequence-inspect)", "var(--pin-partial)",
  ];
  // Split squares: which state color each triangle takes (top, left,
  // bottom, right), as PopTracker's triangleValues.
  const TRIANGLES: [number, number, number, number][] = [
    [0, 0, 0, 0], [1, 1, 1, 1], [2, 2, 2, 2], [2, 2, 1, 1],
    [4, 4, 4, 4], [4, 4, 1, 1], [2, 2, 4, 4], [4, 2, 1, 1],
    [8, 8, 8, 8], [8, 8, 1, 1], [2, 2, 8, 8], [8, 2, 1, 1],
    [4, 4, 8, 8], [4, 8, 1, 1], [4, 2, 8, 8], [4, 2, 1, 8],
  ];

  /** The pin's fill: one color, or four triangles when split. */
  function pinFill(state: number): string {
    if (!pack.splitPins) return STATE_COLORS[state] ?? "#000";
    const [t, l, b, r] = TRIANGLES[state].map((v) => STATE_COLORS[v]);
    if (t === l && l === b && b === r) return t;
    return `conic-gradient(from -45deg, ${t} 0 25%, ${r} 0 50%, ${b} 0 75%, ${l} 0)`;
  }

  // PopTracker's hint glow colors (MapWidget::HighlightColors).
  const HIGHLIGHT: Record<number, { color: string; label: string }> = {
    [Highlight.Avoid]: { color: "var(--hint)", label: "Hinted: avoid" },
    [Highlight.NoPriority]: { color: "var(--hint)", label: "Hinted: no priority" },
    [Highlight.Unspecified]: { color: "var(--hint)", label: "Hinted" },
    [Highlight.Priority]: { color: "var(--hint)", label: "Hinted: priority" },
  };

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") popup = null;
  }
</script>

{#snippet details(l: { id: number; name: string }, s: number)}
  {@const h = hintSlot ? ap.hints[hintSlot.id]?.find((x) => x.finding_me && x.location_id === l.id) : undefined}
  <div class="details">
    {#if h}<HintNote hint={h} />{/if}
    <!-- Explain with whatever colors the pins: UT, or the pack's rules.
         Only what is not in logic needs explaining. -->
    {#if (pack.levels.sections[s] ?? Level.Normal) !== Level.Normal}
      {#if pack.logic?.active === "ut" && hintSlot && utTracking}
        <Explain slot={hintSlot.id} location={l.id} />
      {:else}
        <PackExplain section={s} />
      {/if}
    {/if}
    {#if hintSlot && (pack.highlights[s] ?? 0) === Highlight.None}
      <!-- Last, after everything known about the check; asks first. -->
      <AskHint slot={hintSlot} location={l.name} />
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
              title="{pack.view?.locations[p.location].name} ({pack.pinRemaining(p)} left)"
              aria-label={pack.view?.locations[p.location].name}
              onclick={() => (popup = popup?.index === ip.index ? null : ip)}
            ><span class="shape"><span class="fill"></span></span></button>
          {/each}
          {#each here as h, i (i)}
            <div
              class="here"
              style:left="{h.x - hereSize / 2}px"
              style:top="{h.y - hereSize / 2}px"
              style:width="{hereSize}px"
              style:height="{hereSize}px"
              title="You are here"
            >
              <span class="here-dot"></span>
            </div>
          {/each}
        {/if}
      </div>
      {#if natW > 0}
        <!-- Badges in screen space, so they stay readable at any zoom. -->
        <div class="overlay" aria-hidden="true">
          {#each pins as ip (ip.index)}
            {@const p = ip.pin}
            {@const n = pack.showCounts ? pack.pinRemaining(p) : 0}
            {@const hinted = !!HIGHLIGHT[pack.pinHighlight(p)]}
            {#if n > 1 || hinted}
              {@const g = pinBox(p)}
              {@const [ax, ay] = CORNER[shapeOf(p)] ?? [1, 0]}
              {#if hinted}
                <span
                  class="hint-dot"
                  style:left="{tx + (p.x + (ax - 0.5) * g.outer) * k}px"
                  style:top="{ty + (p.y + (ay - 0.5) * g.outer) * k}px"
                  style:--d="{Math.max(3, g.outer * k * 0.4)}px"
                  style:--ring="{Math.max(1, g.border * k)}px"
                ></span>
              {/if}
              {#if n > 1}
                <!-- Sized with the pin as drawn, like the hint dot; beside the
                     dot when there is one. -->
                <div
                  class="badges"
                  class:beside={hinted}
                  style:left="{tx + (p.x + (ax - 0.5) * g.outer) * k + (hinted ? Math.max(3, g.outer * k * 0.4) / 2 + 1 : 0)}px"
                  style:top="{ty + (p.y + (ay - 0.5) * g.outer) * k}px"
                  style:font-size="{Math.max(6, g.outer * k * 0.55)}px"
                >
                  <span class="count">{n}</span>
                </div>
              {/if}
            {/if}
          {/each}
        </div>
      {/if}
      {#if natW < 0}<p class="empty">The image {map.img} is missing from the pack.</p>{/if}
    {/if}

    {#if popup && popupPos && pack.view}
      {@const loc = pack.view.locations[popup.pin.location]}
      {#key popup.index}
      <div class="popup" bind:offsetHeight={popupH} style:left="{popupPos.left}px" style:top="{popupPos.top}px" style:max-height="{popupPos.maxHeight}px" style:transform-origin={popupPos.origin}>
        <div class="title">
          <strong>{loc.name}</strong>
          <button class="x" onclick={() => (popup = null)} aria-label="Close"><X size={14} /></button>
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
              <!-- As the In Logic rows: state, hint mark, name. -->
              <span class="state" title={STATE_LABEL[levelKind(done ? Level.Cleared : (pack.levels.sections[own] ?? Level.Normal))]}><StateIcon kind={levelKind(done ? Level.Cleared : (pack.levels.sections[own] ?? Level.Normal))} /></span>
              {#if HIGHLIGHT[pack.highlights[s] ?? 0]}
                {@const hl = HIGHLIGHT[pack.highlights[s]]}
                <span class="hint" style:color={hl.color} title={hl.label}><HintIcon size={13} aria-hidden="true" /></span>
              {/if}
              <span class="name">{shownName}</span>
              {#if def.item_count > 1 && !done}<span class="left">{left}/{def.item_count} left</span>{/if}
            {/snippet}
            {#if one && hasDetails(one.id, s)}
              <button class="sname open" aria-expanded={openLoc === one.id} onclick={() => toggle(one.id)}>{@render label()}</button>
              {#if openLoc === one.id}{@render details(one, s)}{/if}
            {:else if one}
              <div class="sname">{@render label()}</div>
            {:else}
              <div class="sname">{@render label()}</div>
              {#each locs as l (l.id)}
                {#if hasDetails(l.id, s)}
                  <button class="lname" aria-expanded={openLoc === l.id} onclick={() => toggle(l.id)}>{l.name}</button>
                  {#if openLoc === l.id}{@render details(l, s)}{/if}
                {:else}
                  <div class="lname static">{l.name}</div>
                {/if}
              {/each}
            {/if}
          </div>
        {/each}
      </div>
      {/key}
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
    font-size: var(--text-sm);
    color: var(--text-dim);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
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
    line-height: 1;
    font-weight: 700;
  }
  /* A hinted pin: a dot on its upper-right corner, sized with the pin. */
  .hint-dot {
    position: absolute;
    width: var(--d);
    height: var(--d);
    transform: translate(-50%, -50%);
    border-radius: 50%;
    background: var(--hint);
    /* Outlined like the pins: their border, at the same zoom. */
    box-shadow: 0 0 0 var(--ring) #000;
  }
  .badges.beside {
    transform: translate(0, -60%);
  }
  .badges .count {
    color: #fff;
    background: rgba(0, 0, 0, 0.75);
    border-radius: 0.3em;
    padding: 0.1em 0.3em;
  }
  .layer {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .here {
    position: absolute;
    pointer-events: none;
    display: grid;
    place-items: center;
    z-index: 2;
  }
  /* A pulsing halo behind the dot so it stands out on busy maps. */
  .here::before {
    content: "";
    grid-area: 1 / 1;
    width: 100%;
    height: 100%;
    border-radius: 50%;
    background: rgb(63 169 255 / 0.35);
    animation: here-pulse 1.6s ease-out infinite;
  }
  .here-dot {
    grid-area: 1 / 1;
    width: 55%;
    height: 55%;
    border-radius: 50%;
    background: #3fa9ff;
    border: 2px solid #fff;
    box-shadow: 0 0 0 2px rgb(0 0 0 / 0.6), 0 0 8px #3fa9ff;
  }
  @keyframes here-pulse {
    from {
      transform: scale(0.5);
      opacity: 1;
    }
    to {
      transform: scale(1.3);
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .here::before {
      animation: none;
      transform: scale(0.9);
    }
  }
  .layer > img {
    display: block;
    user-select: none;
  }
  .pixelated > img {
    image-rendering: pixelated;
  }
  /* Pins: the button stays unclipped so the hint glow can show around
     the shape; .shape draws the border, .fill the state colors. */
  .pin {
    position: absolute;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
    --pin-border: #000;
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
    /* Not the app's gray button hover: it shows around non-square shapes. */
    background: none;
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
  /* Section dots in the popup, in the pins' colors. */
  .lvl-normal {
    --pin-color: var(--pin-normal);
  }
  .lvl-none {
    --pin-color: var(--pin-none);
  }
  .lvl-partial,
  .lvl-sequence {
    --pin-color: var(--pin-sequence);
  }
  .lvl-inspect {
    --pin-color: var(--pin-inspect);
  }
  .lvl-cleared {
    --pin-color: var(--pin-cleared);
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
    animation: grow-in var(--motion) var(--ease-out);
    position: absolute;
    z-index: 10;
    box-sizing: border-box;
    width: 300px;
    overflow: auto;
    padding: var(--space-2);
    font-size: var(--text-sm);
    cursor: default;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.5);
  }
  .title {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }
  .x {
    background: none;
    border: none;
    color: var(--text-dim);
    cursor: pointer;
  }
  .section {
    padding: var(--space-1) 0;
    border-top: 1px solid var(--border);
  }
  .sname {
    display: flex;
    align-items: center;
    gap: var(--space-2);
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
    border-radius: var(--radius-sm);
  }
  /* Nothing to open: plain text, not a button. */
  .lname.static {
    cursor: default;
  }
  button.sname:hover,
  button.lname:hover,
  button[aria-expanded="true"] {
    background: var(--bg-hover);
  }
  /* Under the name, past the state icon, as in the In Logic list. */
  .details {
    margin: var(--space-1) 0 var(--space-2) calc(13px + var(--space-2));
  }
  .state {
    display: inline-flex;
    flex: none;
    color: var(--pin-color);
  }
  .hint {
    text-shadow: 0 0 2px #000;
  }
  .left {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .section.done .sname {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  .section.done .state {
    color: var(--text-dim);
  }
  /* One check of a section that holds several, indented under it. */
  .lname {
    display: block;
    width: calc(100% - 0.9rem);
    margin-left: var(--space-5);
    padding: 0.05rem var(--space-1);
    font: inherit;
    font-size: var(--text-sm);
    color: var(--text);
    text-align: left;
    background: none;
    border: none;
  }
</style>
