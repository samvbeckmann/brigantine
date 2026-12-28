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
  import LocateIcon from "@lucide/svelte/icons/locate";
  import LocateFixedIcon from "@lucide/svelte/icons/locate-fixed";
  import FilterCards from "../ui/FilterCards.svelte";
  import OptionsMenu from "../ui/OptionsMenu.svelte";
  import { utClient } from "../ut/client";
  import { ut } from "../ut/store.svelte";
  import type { PositionPoint } from "../ut/types";
  import { Camera } from "./camera.svelte";
  import MapPopup from "./MapPopup.svelte";
  import { hintMark, pinBox, pinCorner, pinFill, pinShape } from "./pins";
  import { popupFilter } from "./popupFilter.svelte";
  import { pack, type IndexedPin } from "./store.svelte";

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

  const cam = new Camera();

  // Following the player: the view stays centered on the "you are here"
  // marker as it moves, switching map tabs when the player changes map.
  // Panning, or double-clicking to refit, stops following.
  let following = $derived(follow.on);
  /** Whether the tracked slot's game reports the player's position. */
  const canFollow = $derived(pack.bound != null && ut.positions[String(pack.bound)] !== undefined);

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
    cam.followTo(here[0], true);
    if (!here.length) void findPlayer();
  }

  // Keep the player centered as they move, or find them on another map.
  $effect(() => {
    // A position briefly missing (a reconnect, a map change) pauses
    // following rather than turning it off.
    if (!following || !canFollow) return;
    const pts = here;
    if (cam.natW <= 0) return;
    // Only the view on screen moves or switches tabs.
    if (!cam.box?.clientWidth) return;
    if (pts.length) untrack(() => !cam.zooming && cam.centerOn(pts[0], true));
    else void findPlayer();
  });

  $effect(() => {
    if (!cam.box) return;
    const ro = new ResizeObserver(() => {
      // A view shown again (its tab chosen) while following picks the
      // player up; otherwise refit until the user has moved the map.
      if (untrack(() => follow.on)) cam.followTo(here[0]);
      else if (cam.fitted) cam.fit();
    });
    ro.observe(cam.box);
    return () => ro.disconnect();
  });

  // A new map image: wait for its size, then fit.
  $effect(() => {
    void src;
    cam.natW = cam.natH = 0;
    popup = null;
  });

  function loaded(e: Event) {
    const img = e.target as HTMLImageElement;
    cam.natW = img.naturalWidth;
    cam.natH = img.naturalHeight;
    if (following && cam.box) {
      // Changed map while following: zoom in on the player on this map.
      cam.followZoom();
      if (here.length) cam.centerOn(here[0]);
      else if (cam.box.clientWidth) void findPlayer();
    } else {
      cam.fit();
    }
  }

  function wheel(e: WheelEvent) {
    // Over the popup the wheel scrolls the popup, not the map.
    if ((e.target as Element).closest(".popup")) return;
    e.preventDefault();
    // While following, zoom around the player so they stay centered.
    cam.wheel(e, following && here.length > 0);
  }
  /** Whether an event is on the map itself, not something over it. */
  const onMap = (e: Event) => !(e.target as Element).closest(".pin, .popup, .map-controls");

  // The open pin popup, placed in panel coordinates next to the pin.
  let popup: IndexedPin | null = $state(null);
  /** The popup's rendered height, so it can be moved up to stay on screen. */
  let popupH = $state(0);
  let boxW = $state(0);
  let boxH = $state(0);
  const popupPos = $derived.by(() => {
    if (!popup || !cam.box) return null;
    const { outer } = pinBox(popup.pin, map);
    const { k, tx, ty } = cam;
    const x = tx + popup.pin.x * k + (outer * k) / 2 + 6;
    const y = ty + popup.pin.y * k - 10;
    const pw = 340;
    const maxHeight = boxH - 8;
    const h = Math.min(popupH, maxHeight);
    const left = Math.max(4, Math.min(x, boxW - pw - 4));
    const top = Math.max(4, Math.min(y, boxH - h - 4));
    // Where the pin is, seen from the popup, so it grows out of the pin.
    const origin = `${tx + popup.pin.x * k - left}px ${ty + popup.pin.y * k - top}px`;
    return { left, top, maxHeight, origin };
  });

  // Every section's checks, for the popup and so skipped ones gray their pins.
  $effect(() => pack.useSectionLocs());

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
    bind:this={cam.box}
    bind:clientWidth={boxW}
    bind:clientHeight={boxH}
    onwheel={wheel}
    onpointerdown={(e) => e.button === 0 && onMap(e) && cam.grab(e)}
    onpointermove={(e) => cam.drag(e) && (follow.on = false)}
    onpointerup={() => cam.release() && (popup = null)}
    onpointercancel={() => cam.release()}
    onlostpointercapture={() => cam.release()}
    ondblclick={(e) => { if (onMap(e)) { follow.on = false; cam.fit(); } }}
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
          <FilterCards
            cards={[
              { key: "breaks", kind: "break", label: "Sequence breaks", on: popupFilter.on.breaks, title: "Checks reachable only by skipping something the logic expects" },
              { key: "out", kind: "out", label: "Out of logic", on: popupFilter.on.out, title: "Checks that are not in logic" },
              { key: "skipped", kind: "skipped", label: "Skipped", on: popupFilter.on.skipped, title: "Checks you marked as skipped" },
              { key: "checked", kind: "done", label: "Checked", on: popupFilter.on.checked, title: "Checks already done" },
            ]}
            onchange={(k, on) => popupFilter.set(k as keyof typeof popupFilter.on, on)}
          />
        </OptionsMenu>
      </div>
      <div class="layer" style:transform="translate({cam.tx}px, {cam.ty}px) scale({cam.k})" class:pixelated={!smooth}>
        <img {src} alt={mapName} onload={loaded} onerror={() => (cam.natW = cam.natH = -1)} draggable="false" />
        {#if cam.natW > 0}
          {#each pins as ip (ip.index)}
            {@const p = ip.pin}
            {@const g = pinBox(p, map)}
            <button
              class="pin shape-{pinShape(p, map)}"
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
      {#if cam.natW > 0}
        <!-- Badges in screen space, so they stay readable at any zoom. -->
        <div class="overlay" aria-hidden="true">
          {#each pins as ip (ip.index)}
            {@const p = ip.pin}
            {@const n = pack.showCounts ? pack.pinRemaining(p) : 0}
            {@const hinted = !!hintMark(pack.pinHighlight(p))}
            {#if n > 1 || hinted}
              {@const g = pinBox(p, map)}
              {@const [ax, ay] = pinCorner(pinShape(p, map))}
              {#if hinted}
                <span
                  class="hint-dot"
                  style:left="{cam.tx + (p.x + (ax - 0.5) * g.outer) * cam.k}px"
                  style:top="{cam.ty + (p.y + (ay - 0.5) * g.outer) * cam.k}px"
                  style:--d="{Math.max(3, g.outer * cam.k * 0.4)}px"
                  style:--ring="{Math.max(1, g.border * cam.k)}px"
                ></span>
              {/if}
              {#if n > 1}
                <!-- Sized with the pin as drawn, like the hint dot; beside the
                     dot when there is one. -->
                <div
                  class="badges"
                  class:beside={hinted}
                  style:left="{cam.tx + (p.x + (ax - 0.5) * g.outer) * cam.k + (hinted ? Math.max(3, g.outer * cam.k * 0.4) / 2 + 1 : 0)}px"
                  style:top="{cam.ty + (p.y + (ay - 0.5) * g.outer) * cam.k}px"
                  style:font-size="{Math.max(6, g.outer * cam.k * 0.55)}px"
                >
                  <span class="count">{n}</span>
                </div>
              {/if}
            {/if}
          {/each}
        </div>
      {/if}
      {#if cam.natW < 0}<p class="empty">The image {map.img} is missing from the pack.</p>{/if}
    {/if}

    {#if popup && popupPos && pack.view}
      {#key popup.index}
      <div class="popup" bind:offsetHeight={popupH} style:left="{popupPos.left}px" style:top="{popupPos.top}px" style:max-height="{popupPos.maxHeight}px" style:transform-origin={popupPos.origin}>
        <MapPopup pin={popup.pin} onclose={() => (popup = null)} />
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
  /* The map shown: accent text on a filled pill. */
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
    /* The app's accent; magenta marks your name in text, not places. */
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
    border-radius: var(--radius);
  }
  .follow:hover:not(:disabled),
  .map-controls :global(.options-button:hover) {
    color: var(--text);
    background: var(--bg-hover);
  }
  /* Following, or the filter open: a filled accent button, so it reads as
     on at a glance. */
  .follow.on,
  .follow.on:hover:not(:disabled),
  .map-controls :global(.options-button[aria-expanded="true"]) {
    color: var(--accent-text);
    background: var(--accent);
    border-color: var(--accent);
  }
  .follow:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .popup {
    animation: grow-in var(--motion) var(--ease-out);
    position: absolute;
    z-index: 10;
    box-sizing: border-box;
    width: 340px;
    overflow: auto;
    /* Its rows run edge to edge, as in In Logic, but start under the title:
       there is no fold arrow to clear. */
    --row-start: var(--space-3);
    padding: 0 0 var(--space-2);
    font-size: var(--text-md);
    cursor: default;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.5);
  }
</style>
