<script lang="ts">
  // What a new user needs, in order, in the map's place until a pack is open:
  // a room, Archipelago, Universal Tracker, the bridge, and a pack. The pack
  // comes last, as opening one puts the map here instead.
  import type { Snippet } from "svelte";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { ap } from "../ap/store.svelte";
  import { ut } from "../ut/store.svelte";
  import { pack } from "../pack/store.svelte";
  import { shell } from "../shell.svelte";
  import { openExternal } from "../overview/client";

  const LINKS = {
    archipelago: "https://github.com/ArchipelagoMW/Archipelago/releases/latest",
    tracker: "https://github.com/FarisTheAncient/Archipelago/releases/latest",
    packs: "https://github.com/black-sliver/PopTracker#supportedtested-packs",
  };

  const HIDE = "brigantine.hideSetup";
  let hidden = $state(localStorage.getItem(HIDE) === "true");
  function setHidden(on: boolean) {
    hidden = on;
    localStorage.setItem(HIDE, String(on));
  }

  const joined = $derived(ap.connected.length > 0);
  /** A slot that was added but isn't connected, for what went wrong. */
  const stuck = $derived(ap.slots.map((s) => ({ name: s.name, status: s.status })).find((s) => "error" in s.status && s.status.error));

  const status = $derived(ut.status);
  const hasAp = $derived(!!status?.ap_dir);
  const hasUt = $derived(hasAp && !!status?.ut_installed);
  const hasBridge = $derived(hasUt && status?.bridge === "current");
  /** Connected slots Universal Tracker can't rebuild without their YAML. */
  const yamlless = $derived(ap.connected.filter((s) => ut.slots[s.id]?.needs_yaml && !ut.slots[s.id].ok));

  const games = $derived(new Set(ap.connected.flatMap((s) => (s.game ? [s.game.trim().toLowerCase()] : []))));
  const installed = $derived(pack.library?.packs ?? []);
  const matching = $derived(installed.filter((p) => games.has(p.game_name.trim().toLowerCase())));

  const done = $derived([joined, hasAp, hasUt, hasBridge, ...(yamlless.length ? [false] : []), false]);
  /** The first step left is the one spelled out. */
  const next = $derived(done.indexOf(false));
  const finished = $derived(done.filter(Boolean).length);
  /** Another step the user opened, by title: they can be done in any order. */
  let peek: string | null = $state(null);

  /** Looks again at what is installed; Brigantine doesn't watch the folders. */
  function look() {
    void ut.refresh();
    void pack.refreshLibrary();
  }
  $effect(look);

  // The last piece turned up while connected, as when Universal Tracker is
  // added after the bridge: tracking only starts by itself on connecting.
  let waiting = false;
  $effect(() => {
    if (!joined || !status) return;
    if (!hasBridge) waiting = true;
    else if (waiting) {
      waiting = false;
      if (status.state === "stopped") void ut.restart();
    }
  });
</script>

<!-- Back from a download or a file window: see what changed. -->
<svelte:window onfocus={look} />

{#snippet step(index: number, title: string, body: Snippet)}
  {@const open = !done[index] && (index === next || peek === title)}
  <li class:done={done[index]} class:next={index === next} aria-current={index === next ? "step" : undefined}>
    <span class="mark" aria-hidden="true">{#if done[index]}<Check size={14} strokeWidth={3} />{:else}{index + 1}{/if}</span>
    <div class="what">
      <h3>
        {#if done[index] || index === next}{title}{#if done[index]}<span class="sr">(done)</span>{/if}
        {:else}<button class="fold" aria-expanded={open} onclick={() => (peek = open ? null : title)}>{title}<ChevronDown size={14} aria-hidden="true" /></button>{/if}
      </h3>
      {#if open}{@render body()}{/if}
    </div>
  </li>
{/snippet}

{#snippet room()}
  <p>Type the room's address, your slot name and the password, if there is one, in the bar at the top.</p>
  {#if stuck}
    <p class="error">{stuck.name}: {"error" in stuck.status ? stuck.status.error : ""}</p>
  {:else if ap.slots.length}
    <p>Connecting…</p>
  {:else}
    <div class="actions"><button class:primary={next === 0} onclick={() => shell.focusConnect()}>Enter the address</button></div>
  {/if}
{/snippet}

{#snippet archipelago()}
  <p>Brigantine uses your own copy to work out which checks you can reach. If it's installed somewhere unusual, choose its folder in Options.</p>
  <div class="actions">
    <button class:primary={next === 1} onclick={() => openExternal(LINKS.archipelago)}>Get Archipelago</button>
    <button onclick={() => (shell.optionsOpen = true)}>Choose its folder</button>
  </div>
{/snippet}

{#snippet tracker()}
  <p>
    Download <code>tracker.apworld</code> and put it in
    {#if status?.ap_dir}<code>{status.ap_dir}\custom_worlds</code>{:else}Archipelago's <code>custom_worlds</code> folder{/if}. If your game's world is a separate
    <code>.apworld</code>, it goes there too.
  </p>
  <div class="actions"><button class:primary={next === 2} onclick={() => openExternal(LINKS.tracker)}>Get Universal Tracker</button></div>
{/snippet}

{#snippet bridge()}
  <p>
    {status?.bridge === "outdated" ? "The one you have is from another version of Brigantine." : "This is how Brigantine asks Universal Tracker for logic."}
    It adds one file, <code>brigantine_bridge.apworld</code>, to the same folder.
  </p>
  <div class="actions">
    <button class:primary={next === 3} disabled={!hasUt} onclick={() => ut.installBridge()}>{status?.bridge === "outdated" ? "Update the bridge" : "Add the bridge"}</button>
  </div>
  {#if ut.error}<p class="error">{ut.error}</p>{/if}
{/snippet}

{#snippet yaml()}
  <p>
    Universal Tracker can't rebuild {yamlless.map((s) => s.name).join(" or ")} without it. Copy the YAML you sent in for this room to
    <code>{status?.ap_dir}\Players</code>.
  </p>
  <div class="actions"><button class:primary={next === 4} onclick={() => ut.restart()}>Try again</button></div>
{/snippet}

{#snippet map()}
  {#if matching.length}
    <p>You have {matching.length === 1 ? "one" : "some"} for your game:</p>
    <div class="actions">
      {#each matching as p (p.path)}
        {#each p.variants as v (v.uid)}
          <button class:primary={matching.length === 1 && p.variants.length === 1} onclick={() => shell.openPack({ path: p.path, variant: v.uid })}
            >{p.name}{p.variants.length > 1 ? `: ${v.display_name}` : ""}</button
          >
        {/each}
      {/each}
    </div>
  {:else}
    <p>
      Maps come from PopTracker packs, and not every game has one. Drop a pack's <code>.zip</code> anywhere on this window{installed.length
        ? ", or choose one you have from the Pack menu"
        : ""}.
    </p>
    <div class="actions"><button onclick={() => openExternal(LINKS.packs)}>Find packs</button></div>
  {/if}
  {#if pack.error}<p class="error">{pack.error}</p>{/if}
{/snippet}

{#if hidden}
  <div class="short">
    {#if pack.error}<p class="error">{pack.error}</p>{/if}
    <p>No pack loaded. Choose a PopTracker pack from the <strong>Pack</strong> menu.</p>
    <button onclick={() => setHidden(false)}>Show setup steps</button>
  </div>
{:else}
  <div class="setup">
    <div class="head">
      <h2>Getting started</h2>
      <span class="count">{finished} of {done.length} done</span>
      <button class="quiet" onclick={() => setHidden(true)}>Hide</button>
    </div>
    <p class="intro">Only the first step is needed for chat, hints and items. The rest add logic and the map.</p>
    <ol>
      {@render step(0, "Join your room", room)}
      {@render step(1, "Install Archipelago", archipelago)}
      {@render step(2, "Add Universal Tracker", tracker)}
      {@render step(3, "Add Brigantine's bridge", bridge)}
      {#if yamlless.length}{@render step(4, "Add your YAML", yaml)}{/if}
      {@render step(done.length - 1, "Open a map", map)}
    </ol>
  </div>
{/if}

<style>
  /* Waits a moment, so it doesn't flash by while a saved pack opens. */
  .setup,
  .short {
    animation: fade-in var(--motion) var(--ease-out) 0.35s backwards;
  }
  .short {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-4);
    padding: var(--space-5);
    text-align: center;
    color: var(--text-dim);
    font-size: var(--text-md);
  }
  .setup {
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    padding: var(--space-4) var(--space-5);
    font-size: var(--text-md);
  }
  .head,
  .intro,
  ol {
    max-width: 34rem;
    margin-inline: auto;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-family: var(--font-serif);
    font-size: 1.2rem;
    font-weight: 400;
  }
  .count,
  .intro {
    color: var(--text-dim);
  }
  .quiet {
    background: none;
    color: var(--text-dim);
  }
  .quiet:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  p {
    margin: 0;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .intro {
    margin-block: var(--space-2) var(--space-4);
  }
  ol {
    padding: 0;
    list-style: none;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-card);
    background: var(--bg-field);
  }
  li {
    display: flex;
    gap: var(--space-4);
    padding: var(--space-3) var(--space-4);
  }
  li + li {
    border-top: 1px solid var(--border-strong);
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 1.4rem;
    height: 1.4rem;
    box-sizing: border-box;
    border: 1px solid var(--border-strong);
    border-radius: 50%;
    color: var(--text-dim);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .next .mark {
    border-color: var(--accent);
    color: var(--accent);
  }
  .done .mark {
    border-color: transparent;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    color: var(--text-dim);
  }
  h3 {
    margin: 0;
    font-size: 0.93rem;
    font-weight: 500;
    line-height: 1.4rem;
    color: var(--text);
  }
  .fold {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    text-align: left;
    color: var(--text-dim);
  }
  .fold:hover {
    background: none;
    color: var(--text);
  }
  .fold :global(svg) {
    transition: transform var(--motion) var(--ease-out);
  }
  .fold[aria-expanded="true"] :global(svg) {
    transform: rotate(180deg);
  }
  .done h3 {
    color: var(--text-dim);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-1);
  }
  .actions button:not(.primary) {
    background: var(--bg-selected);
    border-color: var(--border-strong);
  }
  .actions button:not(.primary, :disabled):hover {
    background: var(--bg-float-hover);
  }
  .error {
    color: var(--danger);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
