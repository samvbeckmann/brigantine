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
  import { shell } from "./shell.svelte";
  import RadioTower from "@lucide/svelte/icons/radio-tower";
  import UpdateIcon from "@lucide/svelte/icons/circle-arrow-up";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import OptionsDialog from "./OptionsDialog.svelte";
  import RoomMenu from "./RoomMenu.svelte";
  import PackMenu from "./pack/PackMenu.svelte";
  import { webTracker } from "./overview/store.svelte";
  import { relay } from "./relay/store.svelte";
  import { updates } from "./updates.svelte";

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

  function toggle(menu: Menu) {
    openMenu = openMenu === menu ? null : menu;
    if (openMenu === "pack") pack.refreshLibrary();
  }

  // The web tracker and the relay follow whichever seed is connected.
  $effect(() => webTracker.follow(ap.room?.seed ?? null));
  $effect(() => relay.follow(ap.room?.seed ?? null));

  const relayRecording = $derived(relay.state === "live" && (relay.status?.state === "following" || relay.status?.state === "connecting"));

  // One dot for both: the relay's state when there is one, else the web tracker's.
  const roomDot = $derived.by((): "on" | "warn" | "bad" | "" => {
    if (relay.link) return relay.error ? "bad" : relayRecording ? "on" : relay.state === "live" ? "warn" : "";
    return webTracker.error ? "bad" : webTracker.data ? "on" : "";
  });
  const roomTitle = $derived(
    { on: "Room: connected", warn: "Room: nothing new is being recorded", bad: "Room: something is wrong", "": relay.link || webTracker.url ? "Room: connecting…" : "The room's relay and web tracker" }[roomDot],
  );

  function closeOnOutside(e: MouseEvent) {
    // By the path: a click can replace what was clicked, such as an icon.
    if (openMenu && !e.composedPath().some((n) => n instanceof Element && n.classList.contains("menu-root"))) openMenu = null;
  }
  function onkey(e: KeyboardEvent) {
    if (e.key !== "Escape" || !openMenu) return;
    document.getElementById(`menu-${openMenu}`)?.focus();
    openMenu = null;
  }
</script>

<svelte:window onclick={closeOnOutside} onkeydown={onkey} />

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
      <button id="menu-room" class="menu-button" onclick={() => toggle("room")} aria-expanded={openMenu === "room"} title={roomTitle} aria-label="Room">
        <span class="wt-dot {roomDot}" aria-hidden="true"></span>
        <span class="label">Room</span><span class="short"><RadioTower size={14} aria-hidden="true" /></span> <ChevronDown class="chevron" size={14} aria-hidden="true" />
      </button>
      {#if openMenu === "room"}
        <RoomMenu streamer={session.settings.streamer_mode} />
      {/if}
    </div>
  {/if}

  <div class="menu-root">
    <button
      id="menu-pack"
      class="menu-button pack-button"
      onclick={() => toggle("pack")}
      aria-expanded={openMenu === "pack"}
      title={pack.loading ? "Loading pack…" : pack.view ? `Pack: ${pack.view.info.name}` : "No pack loaded"}
    >
      {pack.loading ? "Pack…" : "Pack"} <ChevronDown class="chevron" size={14} aria-hidden="true" />
    </button>
    {#if openMenu === "pack"}
      <PackMenu onpack={(choice) => { onpack(choice); openMenu = null; }} />
    {/if}
  </div>

  <div class="menu-root">
    <button id="menu-panels" class="menu-button" onclick={() => toggle("panels")} aria-expanded={openMenu === "panels"}>Panels <ChevronDown class="chevron" size={14} aria-hidden="true" /></button>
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

  <button class="options" title="Options" aria-label="Options" onclick={() => { openMenu = null; shell.optionsOpen = true; }}><SettingsIcon size={16} /></button>

  <WindowButtons />
</header>

<OptionsDialog open={shell.optionsOpen} onclose={() => (shell.optionsOpen = false)} settings={session.settings} {onsettings} />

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
  .wt-dot {
    display: inline-block;
    width: 0.5rem;
    height: 0.5rem;
    margin-right: var(--space-1);
    border-radius: 50%;
    border: 1px solid var(--text-dim);
  }
  .wt-dot.on {
    background: var(--online);
    border-color: var(--online);
  }
  .wt-dot.warn {
    background: var(--pin-sequence);
    border-color: var(--pin-sequence);
  }
  .wt-dot.bad {
    background: var(--danger);
    border-color: var(--danger);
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
</style>
