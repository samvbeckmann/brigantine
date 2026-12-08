<script lang="ts">
  // Connection bar, view menu and profile menu.
  import type { SessionInfo, Settings } from "./backend";
  import { PANELS } from "./panels";
  import ConnectionBar from "./ap/ConnectionBar.svelte";
  import { pack } from "./pack/store.svelte";
  import { ap } from "./ap/store.svelte";
  import { ut } from "./ut/store.svelte";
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

  type Menu = "panels" | "profiles" | "pack";
  let openMenu: Menu | null = $state(null);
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

  function closeOnOutside(e: MouseEvent) {
    if (openMenu && !(e.target as Element).closest(".menu-root")) openMenu = null;
  }
</script>

<svelte:window onclick={closeOnOutside} />

<header>
  <div class="brand" title="Brigantine">⚓ Brigantine</div>

  <ConnectionBar settings={session.settings} {onsettings} />

  {#if error}
    <div class="error" role="alert">{error}</div>
  {/if}

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("pack")} aria-expanded={openMenu === "pack"}>
      Pack: <strong>{pack.loading ? "loading…" : (pack.view?.info.name ?? "none")}</strong> ▾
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
            <select
              value={pack.choice === null ? "" : String(pack.choice)}
              onchange={(e) => {
                const v = (e.currentTarget as HTMLSelectElement).value;
                pack.bind(v === "" ? null : Number(v));
              }}
            >
              <option value="">Automatic ({pack.view.info.game_name || "no game set"})</option>
              {#each ap.slots as s (s.id)}
                <option value={String(s.id)}>{s.name}{s.game ? ` — ${s.game}` : ""}</option>
              {/each}
            </select>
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
            <select
              value={pack.logic?.source ?? "auto"}
              onchange={(e) => pack.setLogic((e.currentTarget as HTMLSelectElement).value as LogicSource)}
            >
              <option value="auto">Automatic</option>
              <option value="pack">Pack rules</option>
              <option value="ut">Universal Tracker</option>
            </select>
          </label>
          <p class="note">
            {#if pack.logic?.active === "ut"}
              Pins coloured by Universal Tracker ({pack.logic.mapped_locations} mapped locations)
            {:else if pack.logic && pack.logic.source !== "pack" && !pack.logic.mapped_locations}
              Pack rules: this pack maps no locations for Universal Tracker
            {:else if pack.logic && pack.logic.source !== "pack" && !pack.logic.ut_available}
              Pack rules: no Universal Tracker results yet
            {:else}
              Pins coloured by the pack's rules
            {/if}
          </p>
          <label class="toggle" title="Let the pack's scripts switch map tabs as you move around in the game">
            <input type="checkbox" checked={pack.autoTab} onchange={(e) => pack.setAutoTab((e.target as HTMLInputElement).checked)} />
            Follow the game (auto-switch tabs)
          </label>
          <label class="toggle" title="Show how many checks are left on each pin">
            <input type="checkbox" checked={pack.showCounts} onchange={(e) => pack.setShowCounts((e.target as HTMLInputElement).checked)} />
            Check counts on pins
          </label>
          <label class="toggle" title="Draw pins with mixed checks as coloured triangles, like PopTracker (off: one blended colour)">
            <input type="checkbox" checked={pack.splitPins} onchange={(e) => pack.setSplitPins((e.target as HTMLInputElement).checked)} />
            Split pin colours
          </label>
          <button role="menuitem" onclick={() => { onpack(null); openMenu = null; }}>Close pack</button>
        {/if}
      </div>
    {/if}
  </div>

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("panels")} aria-expanded={openMenu === "panels"}>Panels ▾</button>
    {#if openMenu === "panels"}
      <div class="menu" role="menu">
        {#each PANELS as p (p.id)}
          <button role="menuitem" onclick={() => { onaddpanel(p.id); openMenu = null; }}>{p.title}</button>
        {/each}
        <hr />
        <button role="menuitem" onclick={() => { onresetlayout(); openMenu = null; }}>Reset layout</button>
        <label class="toggle" title="Hide the server address while streaming">
          <input
            type="checkbox"
            checked={session.settings.streamer_mode}
            onchange={(e) => onsettings({ ...session.settings, streamer_mode: (e.target as HTMLInputElement).checked })}
          />
          Streamer mode
        </label>
        <label class="field" title="Where Archipelago is installed, for Universal Tracker. Leave blank to look in the usual places.">
          Archipelago folder
          <input
            placeholder="Find automatically"
            value={session.settings.archipelago_dir}
            onchange={async (e) => {
              await onsettings({ ...session.settings, archipelago_dir: (e.target as HTMLInputElement).value.trim() });
              ut.refresh();
            }}
          />
        </label>
      </div>
    {/if}
  </div>

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("profiles")} aria-expanded={openMenu === "profiles"}>
      Profile: <strong>{session.profile}</strong> ▾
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
              <button class="delete" title="Delete profile {p.name}" onclick={() => ondelete(p.name)}>✕</button>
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
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.35rem 0.6rem;
    background: var(--bg-bar);
    border-bottom: 1px solid var(--border);
    font-size: 0.85rem;
  }
  .brand {
    font-weight: 700;
    letter-spacing: 0.02em;
    white-space: nowrap;
  }
  .toggle {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    padding: 0.2rem 0.5rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.2rem 0.5rem;
    color: var(--text-dim);
    font-size: 0.8rem;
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
  .menu-root {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 100;
    min-width: 12rem;
    display: flex;
    flex-direction: column;
    padding: 0.3rem;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 6px;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
  }
  .menu button[role="menuitem"] {
    text-align: left;
    background: none;
    border: none;
    flex: 1;
  }
  .menu button[role="menuitem"]:hover {
    background: var(--bg-hover);
  }
  .menu hr {
    width: 100%;
    border: none;
    border-top: 1px solid var(--border);
    margin: 0.3rem 0;
  }
  .profiles {
    min-width: 16rem;
  }
  .packs {
    min-width: 20rem;
    max-width: 30rem;
    max-height: 70vh;
    overflow: auto;
  }
  .pack-name {
    padding: 0.35rem 0.5rem 0.1rem;
    font-weight: 600;
  }
  .pack-name .dim,
  .note {
    color: var(--text-dim);
    font-weight: 400;
  }
  .note {
    margin: 0.3rem 0.5rem;
  }
  .note.bad {
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dirs {
    margin: 0 0.5rem 0.3rem 1.4rem;
    padding: 0;
    color: var(--text-dim);
    word-break: break-all;
  }
  .variant {
    padding-left: 1.2rem;
  }
  .variant.active {
    color: var(--accent);
    font-weight: 700;
  }
  .tracking {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.3rem 0.6rem;
    font-size: 0.8rem;
    color: var(--text-dim);
  }
  .tracking select {
    font: inherit;
    color: var(--text);
    background: var(--bg-bar);
    border: 1px solid var(--border);
    border-radius: 3px;
  }
  .warnings {
    padding: 0.2rem 0.5rem;
    color: var(--text-dim);
  }
  .warnings ul {
    margin: 0.3rem 0 0;
    padding-left: 1rem;
    max-height: 12rem;
    overflow: auto;
    font-size: 0.78rem;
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
    gap: 0.35rem;
    padding: 0.2rem;
  }
  .profiles label {
    display: flex;
    gap: 0.35rem;
    align-items: center;
    color: var(--text-dim);
  }
</style>
