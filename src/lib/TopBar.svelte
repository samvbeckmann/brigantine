<script lang="ts">
  // Connection bar, view menu and profile menu.
  import Anchor from "@lucide/svelte/icons/anchor";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import X from "@lucide/svelte/icons/x";
  import type { SessionInfo, Settings } from "./backend";
  import { PANELS } from "./panels";
  import ConnectionBar from "./ap/ConnectionBar.svelte";
  import { pack } from "./pack/store.svelte";
  import { ap } from "./ap/store.svelte";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import OptionsDialog from "./OptionsDialog.svelte";
  import Select from "./ui/Select.svelte";
  import { webTracker } from "./overview/store.svelte";
  import { openExternal } from "./overview/client";
  import type { LogicSource } from "./pack/types";

  let {
    session,
    error,
    onaddpanel,
    onresetlayout,
    onswitch,
    oncreate,
    ondelete,
    onsettings,
    onpack,
  }: {
    session: SessionInfo;
    error: string | null;
    onaddpanel: (id: string) => void;
    onresetlayout: () => void;
    onswitch: (name: string) => void;
    oncreate: (name: string, forkFrom: string | undefined) => void;
    ondelete: (name: string) => void;
    onsettings: (s: Settings) => void | Promise<void>;
    /** Load a pack (path and variant), or close it with null. */
    onpack: (choice: { path: string; variant: string } | null) => void;
  } = $props();

  type Menu = "panels" | "profiles" | "pack" | "room";
  let openMenu: Menu | null = $state(null);
  let optionsOpen = $state(false);
  let newName = $state("");
  let forkCurrent = $state(true);

  function toggle(menu: Menu) {
    openMenu = openMenu === menu ? null : menu;
    if (openMenu === "pack") pack.refreshLibrary();
  }

  function create(e: Event) {
    e.preventDefault();
    const name = newName.trim();
    if (!name) return;
    oncreate(name, forkCurrent ? session.profile : undefined);
    newName = "";
    openMenu = null;
  }

  // The web tracker follows whichever seed is connected.
  $effect(() => webTracker.follow(ap.room?.seed ?? null));

  function closeOnOutside(e: MouseEvent) {
    if (openMenu && !(e.target as Element).closest(".menu-root")) openMenu = null;
  }
</script>

<svelte:window onclick={closeOnOutside} />

<header>
  <div class="brand" title="Brigantine"><Anchor class="mark" size={14} aria-hidden="true" /> Brigantine</div>

  <ConnectionBar settings={session.settings} {onsettings} />

  {#if error}
    <div class="error" role="alert">{error}</div>
  {/if}

  {#if ap.room}
    <div class="menu-root">
      <button
        class="menu-button"
        onclick={() => toggle("room")}
        aria-expanded={openMenu === "room"}
        title={webTracker.error ?? "The room's web tracker address"}
      >
        <span class="wt-dot" class:on={!!webTracker.data} class:bad={!!webTracker.error} aria-hidden="true"></span>
        Web tracker <ChevronDown size={14} aria-hidden="true" />
      </button>
      {#if openMenu === "room"}
        <div class="menu room" role="menu">
          <label class="field">
            Room or tracker address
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
              Optional. Gives every player's checks and last activity when the server can't, for rooms on a web host.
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
      title={pack.view?.info.name}
    >
      Pack: <strong>{pack.loading ? "loading…" : (pack.view?.info.name ?? "none")}</strong> <ChevronDown size={14} aria-hidden="true" />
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
    <button class="menu-button" onclick={() => toggle("panels")} aria-expanded={openMenu === "panels"}>Panels <ChevronDown size={14} aria-hidden="true" /></button>
    {#if openMenu === "panels"}
      <div class="menu" role="menu">
        {#each PANELS as p (p.id)}
          <button role="menuitem" onclick={() => { onaddpanel(p.id); openMenu = null; }}>{p.title}</button>
        {/each}
        <hr />
        <button role="menuitem" onclick={() => { onresetlayout(); openMenu = null; }}>Reset layout</button>
      </div>
    {/if}
  </div>

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("profiles")} aria-expanded={openMenu === "profiles"}>
      Profile: <strong>{session.profile}</strong> <ChevronDown size={14} aria-hidden="true" />
    </button>
    {#if openMenu === "profiles"}
      <div class="menu profiles" role="menu">
        {#each session.profiles as p (p.name)}
          <div class="profile-row">
            <button
              role="menuitem"
              class:active={p.name === session.profile}
              onclick={() => { if (p.name !== session.profile) onswitch(p.name); openMenu = null; }}
            >{p.name}</button>
            {#if p.name !== session.profile}
              <button class="delete" title="Delete profile {p.name}" aria-label="Delete profile {p.name}" onclick={() => ondelete(p.name)}><X size={14} /></button>
            {/if}
          </div>
        {/each}
        <hr />
        <form onsubmit={create}>
          <input placeholder="New profile name" bind:value={newName} maxlength="64" />
          <label><input type="checkbox" bind:checked={forkCurrent} /> Copy current settings and layout</label>
          <button type="submit" disabled={!newName.trim()}>Create</button>
        </form>
      </div>
    {/if}
  </div>

  <button class="options" title="Options" aria-label="Options" onclick={() => { openMenu = null; optionsOpen = true; }}><SettingsIcon size={16} /></button>
</header>

<OptionsDialog open={optionsOpen} onclose={() => (optionsOpen = false)} settings={session.settings} {onsettings} />

<style>
  header {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-2) var(--space-3);
    background: var(--bg-bar);
    border-bottom: 1px solid var(--border);
    font-size: var(--text-md);
  }
  /* The menus keep their size; when the bar runs short the pack name
     gives way, down to a few letters and an ellipsis. */
  .menu-root {
    flex-shrink: 0;
  }
  .options {
    flex-shrink: 0;
    display: inline-flex;
    padding: var(--space-1);
    color: var(--text-dim);
  }
  .options:hover {
    color: var(--text);
  }
  .menu-root:has(> .pack-button) {
    flex-shrink: 1;
    min-width: 6rem;
  }
  header .menu-button {
    white-space: nowrap;
  }
  .pack-button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 100%;
  }
  .pack-button strong {
    min-width: 0;
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The wordmark: small caps, spaced out, in the accent. */
  .brand {
    font-weight: 600;
    font-size: var(--text-sm);
    letter-spacing: 0.18em;
    text-transform: uppercase;
    color: var(--accent);
    white-space: nowrap;
    display: flex;
    align-items: center;
    gap: var(--space-2);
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
  .profiles {
    min-width: 16rem;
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
  .profile-row {
    display: flex;
  }
  .profile-row .active {
    font-weight: 700;
    color: var(--accent);
  }
  .delete {
    background: none;
    border: none;
    color: var(--text-dim);
  }
  .delete:hover {
    color: var(--danger);
  }
  .profiles form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-1);
  }
  .profiles label {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    color: var(--text-dim);
  }
</style>
