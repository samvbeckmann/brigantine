<script lang="ts" module>
  // Following is one switch for every map view: a pack can lay out each map
  // tab as its own view, and switching tabs must not drop it.
  const follow = $state({ on: false });
</script>

<script lang="ts">
  import { untrack } from "svelte";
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
  import OptionsMenu from "../ui/OptionsMenu.svelte";
  import LocateIcon from "@lucide/svelte/icons/locate";
  import LocateFixedIcon from "@lucide/svelte/icons/locate-fixed";
  import SkipIcon from "@lucide/svelte/icons/circle-chevron-right";
  import UndoIcon from "@lucide/svelte/icons/undo-2";
  import { skips } from "../skips.svelte";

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

  // Following the player: the view stays centered on the "you are here"
  // marker as it moves, switching map tabs when the player changes map.
  // Panning, or double-clicking to refit, stops following.
  let following = $derived(follow.on);
  /** Whether the tracked slot's game reports the player's position. */
  const canFollow = $derived(pack.bound != null && ut.positions[String(pack.bound)] !== undefined);
  /** How far in following zooms, relative to the whole map fitting. */
  const FOLLOW_ZOOM = 3;

  /** A running glide's frame, so a new move or a drag can cancel it. */
  let glide = 0;
  /** Centers the view on a map point; `animate` glides there, moving the
   *  map and its badges together. */
  function centerOn(x: number, y: number, animate = false) {
    if (!box) return;
    viewTo(k, box.clientWidth / 2 - x * k, box.clientHeight / 2 - y * k, animate ? 400 : 0, easeOut);
  }
  const easeOut = (p: number) => 1 - (1 - p) ** 3;
  const easeInOut = (p: number) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2);
  /** Moves the view to a zoom and offset, over `ms` if given. Zoom and
   *  offset ease together in screen space, so the map, pins and badges
   *  all move as one. */
  function viewTo(nk: number, nx: number, ny: number, ms: number, ease: (p: number) => number, zoom = false) {
    cancelAnimationFrame(glide);
    zooming = zoom;
    fitted = false;
    if (!ms || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      k = nk;
      tx = nx;
      ty = ny;
      return;
    }
    const [sk, sx, sy] = [k, tx, ty];
    const t0 = performance.now();
    const step = (t: number) => {
      const p = Math.min(1, (t - t0) / ms);
      const e = ease(p);
      // Zoom eases by ratio, so it feels even at every scale; the offset
      // follows so the target point slides steadily to the center.
      const kk = sk * (nk / sk) ** e;
      const f = nk === sk ? e : (kk - sk) / (nk - sk);
      k = kk;
      tx = sx + (nx - sx) * f;
      ty = sy + (ny - sy) * f;
      if (p < 1) glide = requestAnimationFrame(step);
      else zooming = false;
    };
    glide = requestAnimationFrame(step);
  }
  /** Following's zoom-in is running: the player's moves wait for it. */
  let zooming = false;
  /** Zooms in to following's level and centers on the player; `animate`
   *  eases in and out, for turning following on. */
  function followView(animate = false) {
    if (!box || natW <= 0 || !box.clientWidth) return;
    const fitK = Math.min(box.clientWidth / natW, box.clientHeight / natH) || 1;
    const nk = Math.max(k, fitK * FOLLOW_ZOOM);
    const w = box.clientWidth / 2;
    const h = box.clientHeight / 2;
    // No marker on this map yet: zoom around the middle of the view.
    const [x, y] = here.length ? [here[0].x, here[0].y] : [(w - tx) / k, (h - ty) / k];
    viewTo(nk, w - x * nk, h - y * nk, animate ? 600 : 0, easeInOut, animate);
  }

  /** Switches to a map tab where the player is, if this one has no marker. */
  async function findPlayer() {
    const slot = pack.bound;
    if (slot == null || here.length) return;
    for (let i = 0; i < maps.length; i++) {
      const index = pack.view?.maps.findIndex((m) => m.name === maps[i]) ?? -1;
      if (index < 0 || i === chosen) continue;
      const pts = await utClient.position(slot, index).catch(() => []);
      if (!follow.on) return;
      if (pts.length) {
        chosen = i;
        return;
      }
    }
  }

  function toggleFollow() {
    follow.on = !follow.on;
    if (!follow.on) return;
    followView(true);
    if (!here.length) void findPlayer();
  }

  // Keep the player centered as they move, or find them on another map.
  $effect(() => {
    // A position briefly missing (a reconnect, a map change) pauses
    // following rather than turning it off.
    if (!following || !canFollow) return;
    const pts = here;
    if (natW <= 0) return;
    // Only the view on screen moves or switches tabs.
    if (!box?.clientWidth) return;
    if (pts.length) untrack(() => !zooming && centerOn(pts[0].x, pts[0].y, true));
    else void findPlayer();
  });

  $effect(() => {
    if (!box) return;
    const ro = new ResizeObserver(() => {
      // A view shown again (its tab chosen) while following picks the
      // player up; otherwise refit until the user has moved the map.
      if (untrack(() => follow.on)) followView();
      else if (fitted) fit();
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
    if (following && box) {
      // Changed map while following: zoom in on the player on this map.
      k = (Math.min(box.clientWidth / natW, box.clientHeight / natH) || 1) * FOLLOW_ZOOM;
      if (here.length) centerOn(here[0].x, here[0].y);
      else if (box.clientWidth) void findPlayer();
    } else {
      fit();
    }
  }

  function wheel(e: WheelEvent) {
    // Over the popup the wheel scrolls the popup, not the map.
    if ((e.target as Element).closest(".popup")) return;
    e.preventDefault();
    cancelAnimationFrame(glide);
    if (!box) return;
    const r = box.getBoundingClientRect();
    // While following, zoom around the player so they stay centered.
    const mx = following && here.length ? box.clientWidth / 2 : e.clientX - r.left;
    const my = following && here.length ? box.clientHeight / 2 : e.clientY - r.top;
    const factor = Math.exp(-e.deltaY * 0.0015);
    const nk = Math.min(Math.max(k * factor, 0.05), 20);
    tx = mx - ((mx - tx) * nk) / k;
    ty = my - ((my - ty) * nk) / k;
    k = nk;
    fitted = false;
  }

  let drag: { x: number; y: number; tx: number; ty: number; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as Element).closest(".pin, .popup, .map-controls")) return;
    cancelAnimationFrame(glide);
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
    if (!drag.moved) return;
    follow.on = false;
    tx = drag.tx + dx;
    ty = drag.ty + dy;
    fitted = false;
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
  // Every section's locations, so skipped checks gray their pins.
  $effect(() => {
    void pack.sections; // fetch again when checks come in
    const n = pack.view?.sections.length ?? 0;
    if (!pack.bound || !n) {
      pack.sectionLocs = null;
      return;
    }
    let stale = false;
    packClient.sectionLocations([...Array(n).keys()]).then(
      (r) => {
        if (!stale) pack.sectionLocs = r;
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
  // Which checks location popups list, as In Logic's filter. Everything by
  // default, so a popup is never empty unless asked; remembered.
  type PopupFilter = { breaks: boolean; out: boolean; skipped: boolean; checked: boolean };
  const FILTER_KEY = "brigantine.map.popupFilter";
  function loadPopupFilter(): PopupFilter {
    const all = { breaks: true, out: true, skipped: true, checked: true };
    try {
      return { ...all, ...JSON.parse(localStorage.getItem(FILTER_KEY) ?? "{}") };
    } catch {
      return all;
    }
  }
  let popupFilter: PopupFilter = $state(loadPopupFilter());
  function setPopupFilter(key: keyof PopupFilter, on: boolean) {
    popupFilter = { ...popupFilter, [key]: on };
    localStorage.setItem(FILTER_KEY, JSON.stringify(popupFilter));
  }
  /** A pin's sections that the popup filter lets through. */
  function shownSections(p: Pin) {
    return pack.pinSections(p).filter(({ own, target }) => {
      if (pack.sectionSkipped(target)) return popupFilter.skipped;
      const kind = levelKind(pack.sectionDone(target) ? Level.Cleared : (pack.levels.sections[own] ?? Level.Normal));
      if (kind === "done") return popupFilter.checked;
      if (kind === "break") return popupFilter.breaks;
      if (kind === "out") return popupFilter.out;
      return true;
    });
  }

  const STATE_LABEL: Record<StateKind, string> = {
    in: "In logic",
    break: "Sequence break",
    out: "Out of logic",
    inspect: "Can be looked at",
    done: "Checked",
    skipped: "Skipped",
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

{#snippet skipButton(l: { id: number; name: string })}
  {#if hintSlot}
    {@const off = skips.has(hintSlot.id, l.id)}
    <button
      class="skip-btn"
      title={off ? "Unskip: back to its logic state" : "Skip this check"}
      aria-label={off ? `Unskip ${l.name}` : `Skip ${l.name}`}
      onclick={() => skips.set(hintSlot.id, l.id, !off)}
    >{#if off}<UndoIcon size={13} aria-hidden="true" />{:else}<SkipIcon size={13} aria-hidden="true" />{/if}</button>
  {/if}
{/snippet}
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
    ondblclick={(e) => { if (!(e.target as Element).closest(".pin, .popup, .map-controls")) { follow.on = false; fit(); } }}
  >
    {#if !map}
      <p class="empty">Map “{mapName}” is not in this pack.</p>
    {:else if !src}
      <p class="empty">Map “{mapName}” has no image.</p>
    {:else}
      <div class="map-controls">
        <button
          class="follow"
          class:on={following}
          disabled={!canFollow && !following}
          aria-pressed={following}
          onclick={toggleFollow}
          title={!canFollow
            ? "Follow the player: needs Universal Tracker and a game that reports the player's position"
            : following
              ? "Following the player. Drag the map or click to stop"
              : "Zoom in on the player and follow them"}
          aria-label="Follow the player"
        >{#if following}<LocateFixedIcon size={16} aria-hidden="true" />{:else}<LocateIcon size={16} aria-hidden="true" />{/if}</button>
        <OptionsMenu label="Which checks location popups list">
          <label class="toggle" title="Checks reachable only by skipping something the logic expects"><input type="checkbox" checked={popupFilter.breaks} onchange={(e) => setPopupFilter("breaks", e.currentTarget.checked)} /> Sequence breaks</label>
          <label class="toggle" title="Checks that are not in logic"><input type="checkbox" checked={popupFilter.out} onchange={(e) => setPopupFilter("out", e.currentTarget.checked)} /> Out of logic</label>
          <label class="toggle" title="Checks you marked as skipped"><input type="checkbox" checked={popupFilter.skipped} onchange={(e) => setPopupFilter("skipped", e.currentTarget.checked)} /> Skipped</label>
          <label class="toggle" title="Checks already done"><input type="checkbox" checked={popupFilter.checked} onchange={(e) => setPopupFilter("checked", e.currentTarget.checked)} /> Checked</label>
        </OptionsMenu>
      </div>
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
        {#each shownSections(popup.pin) as { own, target: s } (own)}
          {@const def = pack.view.sections[s]}
          {@const left = pack.sections[s]}
          {@const shownName = pack.view.sections[own].name || def.name || loc.name}
          {@const done = pack.sectionDone(s)}
          {@const skipped = pack.sectionSkipped(s)}
          {@const kind = skipped ? "skipped" : levelKind(done ? Level.Cleared : (pack.levels.sections[own] ?? Level.Normal))}
          {@const locs = hintSlot && !done ? unchecked(s) : []}
          {@const one = locs.length === 1 ? locs[0] : null}
          <div class="section {levelClass(pack.levels.sections[own] ?? Level.Normal)}" class:done={done || skipped} class:skipped>
            {#snippet label()}
              <!-- As the In Logic rows: state, hint mark, name. -->
              <span class="state" title={STATE_LABEL[kind]}><StateIcon {kind} /></span>
              {#if HIGHLIGHT[pack.highlights[s] ?? 0] && !skipped}
                {@const hl = HIGHLIGHT[pack.highlights[s]]}
                <span class="hint" style:color={hl.color} title={hl.label}><HintIcon size={13} aria-hidden="true" /></span>
              {/if}
              <span class="name">{shownName}</span>
              {#if def.item_count > 1 && !done && !skipped}<span class="left">{left - pack.sectionSkips(s)}/{def.item_count} left</span>{/if}
            {/snippet}
            {#if one}
              <div class="row">
                {#if hasDetails(one.id, s)}
                  <button class="sname open" aria-expanded={openLoc === one.id} onclick={() => toggle(one.id)}>{@render label()}</button>
                {:else}
                  <div class="sname">{@render label()}</div>
                {/if}
                {@render skipButton(one)}
              </div>
              {#if openLoc === one.id}{@render details(one, s)}{/if}
            {:else}
              <div class="sname">{@render label()}</div>
              {#each locs as l (l.id)}
                {@const off = skips.has(hintSlot?.id ?? null, l.id)}
                <div class="row sub" class:skipped={off}>
                  {#if hasDetails(l.id, s)}
                    <button class="lname" aria-expanded={openLoc === l.id} onclick={() => toggle(l.id)}>{#if off}<span class="state skip-mark"><StateIcon kind="skipped" size={12} /></span>{/if}{l.name}</button>
                  {:else}
                    <div class="lname static">{#if off}<span class="state skip-mark"><StateIcon kind="skipped" size={12} /></span>{/if}{l.name}</div>
                  {/if}
                  {@render skipButton(l)}
                </div>
                {#if openLoc === l.id}{@render details(l, s)}{/if}
              {/each}
            {/if}
          </div>
        {/each}
        {#if shownSections(popup.pin).length === 0}
          <p class="filtered">Every check here is hidden by the map's filter.</p>
        {/if}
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
    padding: 2px var(--space-2) var(--space-2);
  }
  .switch button {
    font: inherit;
    font-size: var(--text-sm);
    color: var(--text-dim);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius);
    cursor: pointer;
  }
  .switch button:hover {
    color: var(--text);
  }
  /* The map shown: brass text on a filled pill. */
  .switch button.selected {
    color: var(--accent);
    background: var(--bg-selected);
  }
  .viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    cursor: grab;
    touch-action: none;
    background: var(--bg);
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
    background: color-mix(in srgb, var(--accent) 40%, transparent);
    animation: here-pulse 1.6s ease-out infinite;
  }
  .here-dot {
    grid-area: 1 / 1;
    width: 55%;
    height: 55%;
    border-radius: 50%;
    /* You: brass, like your name everywhere else. */
    background: var(--accent);
    border: 2px solid #fff;
    box-shadow: 0 0 0 2px rgb(0 0 0 / 0.6), 0 0 8px var(--accent);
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
  /* Map buttons, floating in the top-right corner. */
  .map-controls {
    position: absolute;
    top: var(--space-2);
    right: var(--space-2);
    z-index: 11;
    display: flex;
    gap: var(--space-1);
    padding: 2px;
    background: color-mix(in srgb, var(--bg-panel) 90%, transparent);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: default;
  }
  .map-controls :global(.options) {
    margin-left: 0;
  }
  /* Line the popup up with the bar's right edge, just below it. */
  .map-controls :global(.options-menu) {
    right: -3px;
    top: calc(100% + 6px);
  }
  /* Both buttons the same square size. */
  .follow,
  .map-controls :global(.options-button) {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    color: var(--text-dim);
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
  }
  .follow:hover:not(:disabled),
  .map-controls :global(.options-button:hover) {
    color: var(--text);
    background: var(--bg-hover);
  }
  /* Following: a filled teal button, so it reads as on at a glance. */
  .follow.on,
  .follow.on:hover:not(:disabled) {
    color: var(--bg);
    background: var(--accent);
    border-color: var(--accent);
  }
  .follow:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .filtered {
    margin: var(--space-2) var(--space-1);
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
  /* One line: the close button fits its icon, so it doesn't stretch the row. */
  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
  }
  .x {
    flex: none;
    display: flex;
    padding: 2px;
    background: none;
    border: none;
    color: var(--text-dim);
    cursor: pointer;
  }
  .x:hover {
    color: var(--text);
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
  /* A row with its skip button at the right, shown on hover. */
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .row > .sname,
  .row > .lname {
    flex: 1;
    min-width: 0;
  }
  .row.sub {
    margin-left: var(--space-5);
  }
  .skip-btn {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    align-self: center;
    padding: 2px;
    color: var(--text-dim);
    background: none;
    border-color: transparent;
    opacity: 0;
  }
  .row:hover > .skip-btn,
  .skip-btn:focus-visible {
    opacity: 1;
  }
  .skip-btn:hover {
    color: var(--text);
    background: var(--bg-hover);
  }
  /* Skipped: gray like checked, not struck through, with the skip mark. */
  .section.skipped .sname {
    text-decoration: none;
  }
  .row.sub.skipped .lname {
    color: var(--text-dim);
  }
  .skip-mark {
    color: var(--text-dim);
    margin-right: var(--space-1);
    vertical-align: -1px;
  }
  /* One check of a section that holds several, indented under it. */
  .lname {
    display: block;
    padding: 0.05rem var(--space-1);
    font: inherit;
    font-size: var(--text-sm);
    color: var(--text);
    text-align: left;
    background: none;
    border: none;
  }
</style>
