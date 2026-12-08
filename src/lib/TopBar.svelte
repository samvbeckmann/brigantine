<script lang="ts">
  // Connection bar (inactive until milestone 1), panel menu and profile menu.
  import type { SessionInfo } from "./backend";
  import { PANELS } from "./panels";

  let {
    session,
    error,
    onaddpanel,
    onresetlayout,
    onswitch,
    oncreate,
    ondelete,
  }: {
    session: SessionInfo;
    error: string | null;
    onaddpanel: (id: string) => void;
    onresetlayout: () => void;
    onswitch: (name: string) => void;
    oncreate: (name: string, forkFrom: string | undefined) => void;
    ondelete: (name: string) => void;
  } = $props();

  let openMenu: "panels" | "profiles" | null = $state(null);
  let newName = $state("");
  let forkCurrent = $state(true);

  function toggle(menu: "panels" | "profiles") {
    openMenu = openMenu === menu ? null : menu;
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

  <form class="connect" onsubmit={(e) => e.preventDefault()}>
    <input placeholder="archipelago.gg:38281" value={session.settings.server} disabled />
    <input placeholder="Slot name" disabled />
    <button disabled title="Connecting arrives in milestone 1">Connect</button>
  </form>

  <div class="spacer"></div>

  {#if error}
    <div class="error" role="alert">{error}</div>
  {/if}

  <div class="menu-root">
    <button class="menu-button" onclick={() => toggle("panels")} aria-expanded={openMenu === "panels"}>Panels ▾</button>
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
  .connect {
    display: flex;
    gap: 0.35rem;
  }
  .connect input {
    width: 11rem;
  }
  .spacer {
    flex: 1;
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
