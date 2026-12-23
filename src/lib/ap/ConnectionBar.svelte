<script lang="ts">
  // Server address and slot entry, plus one chip per slot showing its
  // connection state. Saved slots for the address appear as dashed chips for
  // one-click reconnecting, and earlier rooms are offered in the address box.
  import X from "@lucide/svelte/icons/x";
  import Plus from "@lucide/svelte/icons/plus";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { ap } from "./store.svelte";
  import { apClient } from "./client";
  import type { Settings } from "../backend";
  import type { SlotView } from "./types";

  let {
    settings,
    onsettings,
  }: {
    settings: Settings;
    onsettings: (s: Settings) => void;
  } = $props();

  let server = $state("");
  let slot = $state("");
  let password = $state("");
  let error: string | null = $state(null);
  let menuFor: number | null = $state(null);
  /** With slots in the bar, the form waits behind "Add slot" to leave them room. */
  const folded = $derived(ap.slots.length > 0);
  let adding = $state(false);
  let slotInput: HTMLInputElement | undefined = $state();
  $effect(() => {
    if (adding && folded) slotInput?.focus();
  });

  // Reset the server field whenever the profile (and so its settings) changes.
  $effect(() => {
    server = settings.server;
  });

  const streamer = $derived(settings.streamer_mode);
  const MAX_ROOMS = 5;
  /** With no slots in the bar, a different address is another room. */
  const otherRoom = $derived(ap.slots.length === 0 && server.trim() !== "" && server.trim() !== settings.server.trim());
  /** The saved slots for the address in the box. */
  const roomConnections = $derived(
    otherRoom ? (settings.rooms.find((r) => r.server === server.trim())?.connections ?? []) : settings.connections,
  );
  const saved = $derived(
    roomConnections.filter((c) => !ap.slots.some((s) => s.name.toLowerCase() === c.slot.toLowerCase())),
  );

  async function connect(name: string, pass: string) {
    try {
      error = null;
      const conns = roomConnections;
      const known = conns.find((c) => c.slot.toLowerCase() === name.trim().toLowerCase());
      // A new slot is yours if you have none yet; later ones are tracked.
      const me = known ? known.me : !conns.some((c) => c.me);
      const switching = otherRoom;
      await apClient.connect(server, name, pass, me);
      const typed = server.trim();
      const current = settings.server.trim();
      // Switching rooms keeps the one being left, most recent first.
      const rooms = switching
        ? [
            ...(current ? [{ server: current, connections: settings.connections }] : []),
            ...settings.rooms.filter((r) => r.server !== typed && r.server !== current),
          ].slice(0, MAX_ROOMS)
        : settings.rooms;
      onsettings({
        ...settings,
        server: typed,
        connections: known ? conns : [...conns, { slot: name.trim(), auto_connect: true, me }],
        rooms,
      });
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }

  // With slots in the bar, a new address moves them all to it: a room that
  // was asleep can come back on another port.
  const moving = $derived(ap.slots.length > 0 && server.trim() !== "" && server.trim() !== settings.server.trim());

  async function submit(e: Event) {
    e.preventDefault();
    if (moving) {
      try {
        error = null;
        await apClient.setServer(server);
        onsettings({ ...settings, server: server.trim() });
      } catch (err) {
        error = String(err);
        return;
      }
      if (!slot.trim()) {
        adding = false;
        return;
      }
    }
    if (await connect(slot, password)) {
      slot = "";
      password = "";
      adding = false;
    }
  }

  async function toggleMe(s: SlotView) {
    const me = !s.me;
    try {
      error = null;
      await ap.setMe(s.id, me);
    } catch (e) {
      error = String(e);
      return;
    }
    const lower = s.name.toLowerCase();
    const known = settings.connections.some((c) => c.slot.toLowerCase() === lower);
    onsettings({
      ...settings,
      connections: known
        ? settings.connections.map((c) => (c.slot.toLowerCase() === lower ? { ...c, me } : c))
        : [...settings.connections, { slot: s.name, auto_connect: true, me }],
    });
  }

  function forget(name: string) {
    if (otherRoom) {
      const typed = server.trim();
      onsettings({
        ...settings,
        rooms: settings.rooms.map((r) => (r.server === typed ? { ...r, connections: r.connections.filter((c) => c.slot !== name) } : r)),
      });
    } else {
      onsettings({ ...settings, connections: settings.connections.filter((c) => c.slot !== name) });
    }
  }

  async function act(s: SlotView, what: "disconnect" | "reconnect" | "remove") {
    menuFor = null;
    try {
      error = null;
      if (what === "disconnect") await apClient.disconnect(s.id);
      else if (what === "reconnect") await apClient.reconnect(s.id);
      else await apClient.remove(s.id);
    } catch (e) {
      error = String(e);
    }
  }

  function statusText(s: SlotView): string {
    switch (s.status.state) {
      case "connected":
        return `Connected${s.game ? ` · ${s.game}` : ""}`;
      case "connecting":
        return "Connecting…";
      case "authenticating":
        return "Logging in…";
      case "reconnecting":
        return `Reconnecting in ${s.status.in_secs}s: ${s.status.error}`;
      case "disconnected":
        return s.status.error ? `Disconnected: ${s.status.error}` : "Disconnected";
    }
  }

  function closeMenu(e: MouseEvent) {
    const t = e.target as Element;
    if (menuFor !== null && !t.closest(".chip")) menuFor = null;
    if (adding && !t.closest(".add-root")) adding = false;
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === "Escape") adding = false;
  }
</script>

<svelte:window onclick={closeMenu} onkeydown={onkey} />

{#snippet form()}
  <form class="connect" class:stacked={folded} onsubmit={submit}>
    <input
      class="server"
      type={streamer ? "password" : "text"}
      placeholder="archipelago.gg:38281"
      bind:value={server}
      list={streamer ? undefined : "recent-rooms"}
      title={ap.slots.length > 0 ? "Server address. Change it to move every slot to the new address." : "Server address"}
      aria-label="Server address"
    />
    {#if !streamer}
      <datalist id="recent-rooms">
        {#each settings.rooms as r (r.server)}
          <option value={r.server}>{r.connections.map((c) => c.slot).join(", ")}</option>
        {/each}
      </datalist>
    {/if}
    <input placeholder="Slot name" bind:value={slot} bind:this={slotInput} aria-label="Slot name" />
    <input type="password" placeholder="Password" bind:value={password} class="password" aria-label="Room password" />
    <button type="submit" class="primary" disabled={!server.trim() || (!slot.trim() && !moving)}
      >{moving ? "Change address" : ap.slots.length ? "Add slot" : "Connect"}</button
    >
  </form>
{/snippet}

<div class="bar" class:folded>
  {#if !folded}{@render form()}{/if}

  <div class="chips">
    {#if folded}
      <div class="menu-root add-root">
        <button class="menu-button add" aria-label="Add slot" onclick={() => (adding = !adding)} aria-expanded={adding} title="Add a slot, or change the server address">
          <Plus size={14} aria-hidden="true" /> <span class="label">Add slot</span> <ChevronDown class="chevron" size={14} aria-hidden="true" />
        </button>
        {#if adding}
          <div class="menu add-menu">{@render form()}</div>
        {/if}
      </div>
    {/if}
    {#each ap.slots as s (s.id)}
      <div class="chip state-{s.status.state}" class:open={menuFor === s.id} style:--n={s.name.length} title={statusText(s)}>
        <button class="chip-main" onclick={() => (menuFor = menuFor === s.id ? null : s.id)} aria-haspopup="menu" title={s.name}>
          <span class="dot" aria-hidden="true"></span>
          <span class="name" class:me={s.me}>{s.name}</span>
        </button>
        {#if menuFor === s.id}
          <div class="menu" role="menu">
            <p class="status">{statusText(s)}</p>
            {#if s.slot !== null}<p class="detail">Slot {s.slot} · {s.hint_points} hint points</p>{/if}
            <hr />
            <label class="me-toggle" title="Your slots' names are marked in magenta, and their items and hints go in the Personal Feed. Other slots are still tracked in full.">
              <input type="checkbox" checked={s.me} onchange={() => toggleMe(s)} />
              This is me
            </label>
            <!-- Not connected: try again now (also mid-attempt, which starts it over). -->
            {#if s.status.state !== "connected"}
              <button role="menuitem" onclick={() => act(s, "reconnect")}
                >{s.status.state === "disconnected" ? "Reconnect" : "Reconnect now"}</button
              >
            {/if}
            {#if s.status.state !== "disconnected"}
              <button role="menuitem" onclick={() => act(s, "disconnect")}>Disconnect</button>
            {/if}
            <hr />
            <button role="menuitem" class="remove" onclick={() => act(s, "remove")}>Remove</button>
          </div>
        {/if}
      </div>
    {/each}
    {#each saved as c (c.slot)}
      <div class="chip saved">
        <button class="chip-main" onclick={() => connect(c.slot, password)} disabled={!server.trim()} title="Connect {c.slot}">
          <span class="name">{c.slot}</span>
        </button>
        <button class="forget" onclick={() => forget(c.slot)} title="Forget {c.slot}" aria-label="Forget {c.slot}"><X size={13} /></button>
      </div>
    {/each}
  </div>

  {#if error}<div class="error" role="alert" title={error}>{error}</div>{/if}
</div>

<style>
  .bar {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    /* never squeezed under its own chips, until they are folded */
    min-width: min-content;
    flex: 1;
  }
  .bar.folded {
    min-width: 0;
  }
  .connect {
    display: flex;
    gap: var(--space-2);
  }
  .connect button {
    white-space: nowrap;
  }
  .server {
    width: 12rem;
  }
  .connect input {
    width: 9rem;
  }
  .connect .password {
    width: 6.5rem;
  }
  .connect:not(.stacked) :is(input, button) {
    height: var(--bar-button);
  }
  /* In the Add slot popup: one field per line. */
  .connect.stacked {
    flex-direction: column;
    width: 15rem;
  }
  .connect.stacked input,
  .connect.stacked .server,
  .connect.stacked .password {
    width: 100%;
    box-sizing: border-box;
  }
  .connect.stacked button {
    align-self: flex-start;
  }
  .add-root {
    flex-shrink: 0;
  }
  .add {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--bar-button);
    padding: 0 var(--bar-button-x);
    white-space: nowrap;
    background: none;
    color: var(--text-dim);
  }
  .add:hover {
    color: var(--text);
  }
  .add[aria-expanded="true"] {
    background: var(--bg-selected);
    color: var(--text);
  }
  /* Narrow window: the button keeps only its plus. */
  @media (max-width: 1000px) {
    .bar,
    .connect,
    .connect:not(.stacked) input {
      min-width: 0;
    }
    .add .label,
    .add :global(.chevron) {
      display: none;
    }
  }
  .add-menu {
    left: 0;
    padding: var(--space-3);
  }
  .chips {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
    /* never narrower than one chip: the error beside it gives way instead */
    min-width: min-content;
  }
  /* Folded: one line; short on room, names shorten to a few letters. */
  .folded .chips {
    flex-wrap: nowrap;
    min-width: 0;
  }
  /* Shrinks to the dot and a couple of letters, never less; a short name
     (--n letters) needs less than that and gets no spare room. */
  .folded .chip {
    min-width: min(4rem, calc(var(--n) * 0.9ch + 2.1rem));
    flex-shrink: 1;
  }
  .folded .chip-main {
    min-width: 0;
  }
  .folded .chip .name {
    min-width: 1ch;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .folded .dot {
    flex-shrink: 0;
  }
  /* Slots: a dot and a name, filled only while their menu is open. */
  .chip {
    position: relative;
    display: flex;
    border: 1px solid transparent;
    border-radius: var(--radius);
    color: var(--text-dim);
    transition: background-color var(--motion-fast) ease-out;
  }
  .chip:hover {
    color: var(--text);
  }
  .chip.open {
    background: var(--bg-selected);
    color: var(--text);
  }
  .chip-main {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    border: none;
    background: none;
    border-radius: var(--radius);
    /* The chip's border makes up the rest of the height. */
    height: calc(var(--bar-button) - 2px);
    padding: 0 var(--bar-button-x);
    white-space: nowrap;
  }
  .dot {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--text-dim);
  }
  .state-connected .dot {
    background: #4caf7a;
  }
  /* Still trying: the dot breathes so it reads as in progress. */
  .state-connecting .dot,
  .state-authenticating .dot,
  .state-reconnecting .dot {
    background: #e0b341;
    animation: trying 1.4s ease-in-out infinite;
  }
  @keyframes trying {
    50% {
      opacity: 0.35;
      scale: 0.8;
    }
  }
  .state-disconnected .dot {
    background: var(--danger);
  }
  .saved {
    border: 1px dashed var(--border-strong);
    color: var(--text-dim);
  }
  .forget {
    border: none;
    background: none;
    color: var(--text-dim);
    padding: 0 var(--space-3) 0 0;
    border-radius: var(--radius-pill);
  }
  .menu {
    left: 0;
    min-width: 14rem;
  }
  /* Every row starts at the same edge as the menu's buttons. */
  .menu .status,
  .menu .detail {
    margin: 0;
    padding: var(--space-0) var(--space-3);
  }
  .menu .detail {
    color: var(--text-dim);
  }
  .menu .remove {
    color: var(--danger);
  }
  .me-toggle {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .me-toggle:hover {
    background: var(--bg-float-hover);
  }
  .me-toggle input {
    margin: 0;
  }
  .chip .name.me {
    color: var(--you);
    font-weight: 600;
  }
  /* Hangs under the connect form rather than taking room in the bar. */
  .error {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 90;
    max-width: 30rem;
    padding: var(--space-1) var(--space-3);
    color: var(--danger);
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 4px 12px rgb(0 0 0 / 0.4);
  }
</style>
