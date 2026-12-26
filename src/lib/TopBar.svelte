<script lang="ts">
  import WindowButtons from "./ui/WindowButtons.svelte";
  import { dragWindow } from "./window";
  // Connection bar, pack, room and panel menus, and Options.
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import type { SessionInfo, Settings } from "./backend";
  import { PANELS } from "./panels";
  import ConnectionBar from "./ap/ConnectionBar.svelte";
  import Logo from "./ui/Logo.svelte";
  import { pack } from "./pack/store.svelte";
  import { ap } from "./ap/store.svelte";
  import RadioTower from "@lucide/svelte/icons/radio-tower";
  import UpdateIcon from "@lucide/svelte/icons/circle-arrow-up";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import OptionsDialog from "./OptionsDialog.svelte";
  import Select from "./ui/Select.svelte";
  import { webTracker } from "./overview/store.svelte";
  import { relay } from "./relay/store.svelte";
  import { updates } from "./updates.svelte";
  import { openExternal } from "./overview/client";
  import type { LogicSource } from "./pack/types";

  let {
    session,
    error,
    onaddpanel,
    ispanelopen,
    onresetlayout,
    onsettings,
    onpack,
  }: {
    session: SessionInfo;
    error: string | null;
    onaddpanel: (id: string) => void;
    /** Whether a panel is in the layout. Asked each time the menu opens. */
    ispanelopen: (id: string) => boolean;
    onresetlayout: () => void;
    onsettings: (s: Settings) => void | Promise<void>;
    /** Load a pack (path and variant), or close it with null. */
    onpack: (choice: { path: string; variant: string } | null) => void;
  } = $props();

  type Menu = "panels" | "pack" | "room";
  let openMenu: Menu | null = $state(null);
  let optionsOpen = $state(false);

  function toggle(menu: Menu) {
    openMenu = openMenu === menu ? null : menu;
    if (openMenu === "pack") pack.refreshLibrary();
  }

  // The web tracker and the relay follow whichever seed is connected.
  $effect(() => webTracker.follow(ap.room?.seed ?? null));
  $effect(() => relay.follow(ap.room?.seed ?? null));

  const relayNote = $derived.by(() => {
    if (relay.error) return relay.error;
    if (relay.state === "connecting") return "Connecting…";
    if (relay.state === "live") {
      const s = relay.status;
      if (s?.state === "sleeping") return "Connected. The room is asleep; the relay rejoins when a player wakes it.";
      if (s?.state === "reconnecting") return "Connected, but the relay has lost the room and is looking for it.";
      if (s?.state === "paused") return "Connected. The relay is paused, so nothing new is recorded.";
      if (s?.state === "failed" || s?.state === "idle") return "Connected, but the relay can't follow the room. Whoever runs it needs to look at its admin page.";
      if (s?.state === "archived") return "Connected. This room is archived, so nothing new is recorded.";
      return `Connected. Recording ${relay.players.length} players.`;
    }
    return "Optional. An always-on Brigantine Relay fills in the feed from before you connected, and everyone's checks and deathlinks. Ask whoever runs it for the link.";
  });

  const relayRecording = $derived(relay.state === "live" && (relay.status?.state === "following" || relay.status?.state === "connecting"));

  // One dot for both: the relay's state when there is one, else the web tracker's.
  const roomDot = $derived.by(() => {
    if (relay.link) return relay.error ? "bad" : relayRecording ? "on" : relay.state === "live" ? "warn" : "";
    return webTracker.error ? "bad" : webTracker.data ? "on" : "";
  });
  const roomTitle = $derived(
    relay.link ? `Relay: ${relayNote}` : webTracker.url ? `Web tracker: ${webTracker.error ?? (webTracker.data ? "connected" : "reading…")}` : "The room's relay and web tracker",
  );

  function closeOnOutside(e: MouseEvent) {
    if (openMenu && !(e.target as Element).closest(".menu-root")) openMenu = null;
  }
</script>

<svelte:window onclick={closeOnOutside} />

<!-- The window's title bar too: its empty parts move the window. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_static_element_interactions -->
<header onmousedown={dragWindow}>
  <div class="brand" title="Brigantine"><Logo size={25} />Brigantine</div>

  <ConnectionBar settings={session.settings} {onsettings} />

  {#if error}
    <div class="error" role="alert">{error}</div>
  {/if}

  {#if updates.found}
    <button
      class="update"
      class:bad-text={!!updates.error}
      disabled={updates.busy !== null}
      title={updates.error ?? `Brigantine ${updates.found.version} is out. Click to install it: the app closes and opens again by itself.`}
      onclick={() => updates.install()}
    ><UpdateIcon size={14} aria-hidden="true" />{updates.busy === "installing" ? "Updating…" : updates.error ? "Update failed" : "Update"}</button>
  {/if}

  {#if ap.room}
    <div class="menu-root">
      <button class="menu-button" onclick={() => toggle("room")} aria-expanded={openMenu === "room"} title={roomTitle} aria-label="Room">
        <span class="wt-dot {roomDot}" aria-hidden="true"></span>
        <span class="label">Room</span><span class="short"><RadioTower size={14} aria-hidden="true" /></span> <ChevronDown class="chevron" size={14} aria-hidden="true" />
      </button>
      {#if openMenu === "room"}
        <div class="menu room" role="menu">
          <label class="field">
            Relay link
            <!-- The link holds the room's key, so it is hidden while streaming. -->
            <input
              id="relay-link"
              type={session.settings.streamer_mode ? "password" : "text"}
              autocomplete="off"
              spellcheck="false"
              placeholder="https://…/r/1#…"
              value={relay.link}
              onchange={(e) => relay.setLink((e.target as HTMLInputElement).value)}
              onkeydown={(e) => e.key === "Enter" && relay.setLink((e.target as HTMLInputElement).value)}
            />
          </label>
          <p class="note" class:bad-text={!!relay.error}>{relayNote}</p>
          <hr />
          <label class="field">
            Web tracker address
            <input
              placeholder="https://archipelago.gg/room/…"
              type={session.settings.streamer_mode ? "password" : "text"}
              value={webTracker.url}
              onchange={(e) => webTracker.setUrl((e.target as HTMLInputElement).value)}
              onkeydown={(e) => e.key === "Enter" && webTracker.setUrl((e.target as HTMLInputElement).value)}
            />
          </label>
          <p class="note" class:bad-text={!!webTracker.error}>
            {#if webTracker.error}
              {webTracker.error}
            {:else if webTracker.loading && !webTracker.data}
              Reading…
            {:else if webTracker.readAt}
              Read {webTracker.readAt.toLocaleTimeString()}; refreshed every minute
            {:else}
              {relay.covers ? "Optional. Adds every player's hints; the relay covers the rest." : "Optional, for rooms on a web host. Gives every player's hints, checks and last activity."}
            {/if}
          </p>
          {#if webTracker.url}
            <div class="row">
              <button onclick={() => webTracker.refresh()} disabled={webTracker.loading}>{webTracker.loading ? "Reading…" : "Refresh"}</button>
              {#if webTracker.data}
                <button onclick={() => openExternal(webTracker.data!.tracker_url)}>Open in browser</button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}

  <div class="menu-root">
    <button
      class="menu-button pack-button"
      onclick={() => toggle("pack")}
      aria-expanded={openMenu === "pack"}
      title={pack.loading ? "Loading pack…" : pack.view ? `Pack: ${pack.view.info.name}` : "No pack loaded"}
    >
      {pack.loading ? "Pack…" : "Pack"} <ChevronDown class="chevron" size={14} aria-hidden="true" />
    </button>
    {#if openMenu === "pack"}
      <div class="menu packs" role="menu">
        {#if !pack.library}
          <p class="note">Looking for packs…</p>
        {:else if pack.library.packs.length === 0}
          <p class="note">No packs found. Put PopTracker packs (zip files or folders) in one of:</p>
          <ul class="dirs">{#each pack.library.dirs as d (d)}<li>{d}</li>{/each}</ul>
        {:else}
          {#each pack.library.packs as p (p.path)}
            <div class="pack-name" title={p.path}>{p.name} <span class="dim">{p.version}</span></div>
            {#each p.variants as v (v.uid)}
              <button
                role="menuitem"
                class="variant"
                class:active={pack.view?.info.path === p.path && pack.view?.variant === v.uid}
                onclick={() => { onpack({ path: p.path, variant: v.uid }); openMenu = null; }}
              >{v.display_name}</button>
            {/each}
          {/each}
        {/if}
        {#each pack.library?.broken ?? [] as b (b.path)}
          <p class="note bad" title={b.error}>Unreadable: {b.path}</p>
        {/each}
        {#if pack.view}
          <hr />
          {#if pack.view.warnings.length}
            <details class="warnings">
              <summary>{pack.view.warnings.length} load warning{pack.view.warnings.length === 1 ? "" : "s"}</summary>
              <ul>{#each pack.view.warnings as w, i (i)}<li>{w}</li>{/each}</ul>
            </details>
          {/if}
          <label class="tracking">
            Track slot
            <Select
              label="Track slot"
              value={pack.choice}
              options={[
                { value: null as number | null, label: `Automatic (${pack.view.info.game_name || "no game set"})` },
                ...ap.slots.map((s) => ({ value: s.id as number | null, label: `${s.name}${s.game ? ` — ${s.game}` : ""}` })),
              ]}
              onchange={(v) => pack.bind(v)}
            />
          </label>
          <p class="note">
            {#if pack.bound !== null}
              Tracking {ap.slots.find((s) => s.id === pack.bound)?.name ?? `slot #${pack.bound}`}
            {:else}
              Not tracking a slot yet: connect to Archipelago to fill the tracker
            {/if}
          </p>
          <label class="tracking">
            Logic
            <Select
              label="Logic"
              value={(pack.logic?.source ?? "auto") as LogicSource}
              options={[
                { value: "auto" as LogicSource, label: "Automatic" },
                { value: "pack" as LogicSource, label: "Pack rules" },
                { value: "ut" as LogicSource, label: "Universal Tracker" },
              ]}
              onchange={(v) => pack.setLogic(v)}
            />
          </label>
          <p class="note">
            {#if pack.logic?.active === "ut"}
              Pins colored by Universal Tracker ({pack.logic.mapped_locations} mapped locations)
            {:else if pack.logic && pack.logic.source !== "pack" && !pack.logic.mapped_locations}
              Pack rules: this pack maps no locations for Universal Tracker
            {:else if pack.logic && pack.logic.source !== "pack" && !pack.logic.ut_available}
              Pack rules: no Universal Tracker results yet
            {:else}
              Pins colored by the pack's rules
            {/if}
          </p>
          <button role="menuitem" onclick={() => { onpack(null); openMenu = null; }}>Close pack</button>
        {/if}
      </div>
    {/if}
  </div>

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("panels")} aria-expanded={openMenu === "panels"}>Panels <ChevronDown class="chevron" size={14} aria-hidden="true" /></button>
    {#if openMenu === "panels"}
      <div class="menu" role="menu">
        {#each PANELS as p (p.id)}
          {@const open = ispanelopen(p.id)}
          <button
            role="menuitem"
            class="panel-item"
            title={open ? "Open: brings it to the front" : "Add this panel"}
            aria-label={open ? `${p.title} (open)` : p.title}
            onclick={() => { onaddpanel(p.id); openMenu = null; }}
          ><span class="tick">{#if open}<Check size={14} aria-hidden="true" />{/if}</span>{p.title}</button>
        {/each}
        <hr />
        <button role="menuitem" class="panel-item" onclick={() => { onresetlayout(); openMenu = null; }}><span class="tick"></span>Reset layout</button>
      </div>
    {/if}
  </div>

  <button class="options" title="Options" aria-label="Options" onclick={() => { openMenu = null; optionsOpen = true; }}><SettingsIcon size={16} /></button>

  <WindowButtons />
</header>

<OptionsDialog open={optionsOpen} onclose={() => (optionsOpen = false)} settings={session.settings} {onsettings} />

<style>
  header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    /* Named, as the window buttons undo it to reach the window's edges. */
    --bar-y: 0.45rem;
    --bar-x: 0.75rem;
    /* How tall everything clickable in the bar is, and its sides. */
    --bar-button: 2rem;
    --bar-button-x: 0.7rem;
    padding: var(--bar-y) var(--bar-x);
    background: var(--bg-bar);
    font-size: var(--text-md);
  }
  /* The menus keep their size; when the bar runs short the slot chips give way. */
  .menu-root {
    flex-shrink: 0;
  }
  header .update {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--bar-button);
    padding: 0 var(--bar-button-x);
    border-color: var(--accent);
    background: none;
    color: var(--accent);
    white-space: nowrap;
  }
  header .update.bad-text {
    border-color: var(--danger);
    color: var(--danger);
  }
  .options {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--bar-button);
    height: var(--bar-button);
    padding: 0;
    background: none;
    color: var(--text-dim);
  }
  .options:hover {
    color: var(--text);
  }
  /* Quiet until used: no fill or edge, gray text; filled while open. */
  header .menu-button {
    height: var(--bar-button);
    padding: 0 var(--bar-button-x);
    white-space: nowrap;
    background: none;
    color: var(--text-dim);
  }
  header .menu-button:hover {
    color: var(--text);
  }
  header .menu-button[aria-expanded="true"] {
    background: var(--bg-selected);
    color: var(--text);
  }
  .short {
    display: none;
    vertical-align: -0.15em;
  }
  /* Narrow window: an icon stands in for the label, beside the dot. */
  @media (max-width: 1000px) {
    header .menu-button .label {
      display: none;
    }
    .short {
      display: inline-flex;
    }
  }
  .pack-button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  /* The logo and wordmark: Libre Baskerville in the accent. */
  .brand {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-family: var(--font-serif);
    font-weight: 700;
    font-size: 1.22rem;
    line-height: 1;
    letter-spacing: 0.01em;
    color: var(--accent);
    white-space: nowrap;
  }
  .field input {
    min-width: 16rem;
  }
  .error {
    color: var(--danger);
    max-width: 24rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .menu {
    right: 0;
  }
  .room {
    min-width: 22rem;
  }
  .room .row {
    display: flex;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3) var(--space-2);
  }
  .bad-text {
    color: var(--danger);
    word-break: break-word;
  }
  .wt-dot {
    display: inline-block;
    width: 0.5rem;
    height: 0.5rem;
    margin-right: var(--space-1);
    border-radius: 50%;
    border: 1px solid var(--text-dim);
  }
  .wt-dot.on {
    background: #4caf7a;
    border-color: #4caf7a;
  }
  .wt-dot.warn {
    background: var(--pin-sequence);
    border-color: var(--pin-sequence);
  }
  .wt-dot.bad {
    background: var(--danger);
    border-color: var(--danger);
  }
  .packs {
    min-width: 20rem;
    max-width: 30rem;
    max-height: 70vh;
    overflow: auto;
  }
  .pack-name {
    padding: var(--space-2) var(--space-3) var(--space-0);
    font-weight: 600;
  }
  .pack-name .dim,
  .note {
    color: var(--text-dim);
    font-weight: 400;
  }
  .note {
    margin: var(--space-2) var(--space-3);
  }
  .note.bad {
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dirs {
    margin: 0 var(--space-3) var(--space-2) 1.4rem;
    padding: 0;
    color: var(--text-dim);
    word-break: break-all;
  }
  /* Panels: a check beside each one that is open. */
  .panel-item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .tick {
    display: inline-flex;
    width: 14px;
    color: var(--accent);
  }
  .variant {
    padding-left: var(--space-5);
  }
  .variant.active {
    color: var(--accent);
    font-weight: 700;
  }
  .tracking {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .warnings {
    padding: var(--space-1) var(--space-3);
    color: var(--text-dim);
  }
  .warnings ul {
    margin: var(--space-2) 0 0;
    padding-left: var(--space-5);
    max-height: 12rem;
    overflow: auto;
    font-size: var(--text-sm);
    word-break: break-word;
  }
</style>
