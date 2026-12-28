<script lang="ts">
  // What a room link opens in a browser: In Logic, the Tracker, received
  // items, hints and the feed, fed by the relay alone, for players without Brigantine. The link and who
  // is looking are remembered, so the bare address works from then on.
  import { onMount } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import Burger from "@lucide/svelte/icons/hamburger";
  import LogicIcon from "@lucide/svelte/icons/list-checks";
  import TrackerIcon from "@lucide/svelte/icons/chart-bar-big";
  import ItemsIcon from "@lucide/svelte/icons/package";
  import HintsIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import FeedIcon from "@lucide/svelte/icons/scroll-text";
  import FeedPanel from "../lib/panels/FeedPanel.svelte";
  import HintsPanel from "../lib/panels/HintsPanel.svelte";
  import ReceivedPanel from "../lib/panels/ReceivedPanel.svelte";
  import LogicPanel from "../lib/panels/LogicPanel.svelte";
  import OverviewPanel from "../lib/panels/OverviewPanel.svelte";
  import GraphPanel from "../lib/panels/GraphPanel.svelte";
  import { parseLink, relay } from "../lib/relay/store.svelte";
  import GoIcon from "../lib/ui/GoIcon.svelte";
  import Logo from "../lib/ui/Logo.svelte";
  import StateIcon from "../lib/ui/StateIcon.svelte";
  import type { PanelDef } from "../lib/panels";

  const LINK = "brigantine.room";
  const youKey = (seed: string) => `brigantine.room.you.${seed}`;

  let link: string | null = $state(null);
  /** Who is looking, by slot name; null until they say. */
  let you: string | null = $state(null);
  let choosing = $state(false);

  type View = "logic" | "tracker" | "items" | "hints" | "feed";
  const VIEWS = [
    { id: "logic", title: "In Logic", icon: LogicIcon },
    { id: "feed", title: "Feed", icon: FeedIcon },
    { id: "tracker", title: "Tracker", icon: TrackerIcon },
    { id: "hints", title: "Hints", icon: HintsIcon },
    { id: "items", title: "Items", icon: ItemsIcon },
  ] as const;
  let tab = $state<View>("logic");
  // One panel at a time on a phone; In Logic beside one of the others where
  // there is room for two; In Logic, the Tracker and one more on a wide
  // screen. The buttons switch the last panel shown.
  const two = new MediaQuery("width >= 56rem");
  const three = new MediaQuery("width >= 84rem");
  const last = $derived<View>(
    three.current ? (tab === "logic" || tab === "tracker" ? "feed" : tab) : two.current && tab === "logic" ? "tracker" : tab,
  );
  // All there is to show of a room long over.
  const views = $derived<View[]>(relay.trimmed ? ["tracker"] : three.current ? ["logic", "tracker", last] : two.current ? ["logic", last] : [tab]);
  const tabs = $derived(VIEWS.filter((v) => !views.includes(v.id) || v.id === last));

  function open() {
    const here = location.origin + location.pathname + location.hash;
    const saved = localStorage.getItem(LINK);
    link = parseLink(here) ? here : saved && parseLink(saved) ? saved : null;
    if (link) relay.open(link);
  }

  $effect(() => {
    if (relay.state !== "live" || !relay.seed || !link) return;
    localStorage.setItem(LINK, link);
    you ??= localStorage.getItem(youKey(relay.seed));
  });

  // Your name in the feed takes your color.
  $effect(() => {
    relay.you = you;
  });

  function choose(name: string) {
    you = name;
    choosing = false;
    if (relay.seed) localStorage.setItem(youKey(relay.seed), name);
  }

  onMount(() => {
    open();
    // Phones cut the connection of a page that is not on screen.
    const seen = () => document.visibilityState === "visible" && relay.wake();
    document.addEventListener("visibilitychange", seen);
    window.addEventListener("hashchange", open);
    return () => {
      document.removeEventListener("visibilitychange", seen);
      window.removeEventListener("hashchange", open);
    };
  });

  const known = $derived(relay.players.some((p) => p.name === you));
  const status = $derived.by((): { dot: "ok" | "wait" | "bad"; text: string } => {
    if (relay.state === "failed") return { dot: "bad", text: "Offline" };
    if (relay.state !== "live") return { dot: "wait", text: "Connecting" };
    switch (relay.status?.state) {
      case "following":
        return { dot: "ok", text: "Live" };
      case "sleeping":
        return { dot: "wait", text: "Room asleep" };
      case "archived":
        return { dot: "wait", text: "Finished" };
      case "paused":
      case "idle":
        return { dot: "wait", text: "Paused" };
      case "failed":
        return { dot: "bad", text: "Room unreachable" };
      default:
        return { dot: "wait", text: "Reconnecting" };
    }
  });
  const def = (id: string, title: string) => ({ id, title }) as PanelDef;
</script>

<svelte:head><title>{you && known ? `Brigantine · ${you}` : "Brigantine"}</title></svelte:head>

<div class="page">
  <header>
    <span class="brand"><Logo size={24} /><span>Brigantine<span class="web">Web</span></span></span>
    {#if you && known && !choosing}
      <button class="you" onclick={() => (choosing = true)} title="Not you?" aria-label="You are {you}. Change">{you}</button>
    {/if}
    {#if link}<span class="state {status.dot}" role="status"><span class="dot"></span>{status.text}</span>{/if}
  </header>

  {#if !link}
    <div class="notice">
      <h1>Open your room's link</h1>
      <p>Ask whoever runs the relay for it. It looks like <code>{location.origin}/r/1#…</code></p>
    </div>
  {:else if !relay.players.length}
    <div class="notice">
      {#if relay.state === "failed"}
        <h1>Can't open this room</h1>
        <p>{relay.error}</p>
      {:else}
        <p class="dim">{relay.state === "live" ? "Waiting for the room's players…" : "Connecting…"}</p>
      {/if}
    </div>
  {:else if !you || !known || choosing}
    <main class="who">
      <h1>Who are you?</h1>
      {#each relay.players as p (`${p.team}:${p.slot}`)}
        <button onclick={() => choose(p.name)}>
          <span class="name">{p.name}</span>
          <span class="dim">{p.game}</span>
          {#if p.logic?.goal === "in" && !p.goal}
            <span class="count" title="Go mode: everything needed for the goal is in logic"><GoIcon size={18} /><span class="sr">Go mode</span></span>
          {:else if p.logic?.in_logic === 0 && !p.goal && p.checks < (p.total ?? Infinity)}
            <!-- As in the Tracker: stuck until someone sends an item. -->
            <span class="count bk" title="BK'd: nothing in logic right now"><Burger size={18} aria-hidden="true" /><span class="sr">BK'd: nothing in logic</span></span>
          {:else if p.logic?.in_logic && !p.goal}
            <span class="count num"><StateIcon kind="in" size={14} /> {p.logic.in_logic}<span class="sr"> in logic</span></span>
          {/if}
        </button>
      {/each}
    </main>
  {:else}
    <main class="panels">
      <section class:off={!views.includes("logic")} aria-label="In Logic">
        {#if relay.hasLists}
          <LogicPanel def={def("logic", "In Logic")} slot={you} />
        {:else if relay.state === "live"}
          <p class="notice dim">This relay doesn't work out logic.</p>
        {/if}
      </section>
      <section class:off={!views.includes("tracker")} class="tracker" aria-label="Tracker">
        <OverviewPanel def={def("overview", "Tracker")} {you} />
        <div class="chart"><GraphPanel def={def("graph", "Graph")} /></div>
      </section>
      <section class:off={!views.includes("items")} aria-label="Items">
        <ReceivedPanel def={def("received", "Items")} />
      </section>
      <section class:off={!views.includes("hints")} aria-label="Hints">
        <HintsPanel def={def("hints", "Hints")} />
      </section>
      <section class:off={!views.includes("feed")} aria-label="Feed">
        <FeedPanel def={def("feed", "Full Feed")} />
      </section>
    </main>
    {#if !relay.trimmed}
    <nav class:half={two.current && !three.current} class:third={three.current}>
      {#each tabs as v (v.id)}
        <button aria-current={last === v.id ? "page" : undefined} onclick={() => (tab = v.id)}><v.icon size={20} aria-hidden="true" /> {v.title}</button>
      {/each}
    </nav>
    {/if}
  {/if}
</div>

<style>
  .page {
    height: 100%;
    display: flex;
    flex-direction: column;
    padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left);
    box-sizing: border-box;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
  }
  .brand {
    flex: none;
    white-space: nowrap;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-family: var(--font-serif);
    font-weight: 700;
    font-size: 1.15rem;
    color: var(--accent);
  }
  .web {
    color: var(--text-dim);
    font-weight: 400;
  }
  .you {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--you);
    font-weight: 600;
    background: none;
    text-decoration: underline dotted;
    text-underline-offset: 0.25em;
  }
  .state {
    margin-left: auto;
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--pin-sequence);
  }
  .ok .dot {
    background: var(--pin-normal);
  }
  .bad .dot {
    background: var(--danger);
  }
  h1 {
    margin: 0 0 var(--space-4);
    font-family: var(--font-serif);
    font-size: 1.2rem;
    font-weight: 400;
  }
  .notice {
    padding: var(--space-6) var(--space-5);
    text-align: center;
    line-height: 1.5;
  }
  .notice code {
    overflow-wrap: anywhere;
  }
  .dim {
    color: var(--text-dim);
  }
  .who {
    flex: 1;
    overflow: auto;
    width: 100%;
    max-width: 30rem;
    margin: 0 auto;
    padding: var(--space-5);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .who button {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    padding: var(--space-4) var(--space-5);
    text-align: left;
    flex: none;
  }
  .who .name {
    font-size: 1.1rem;
    font-weight: 600;
  }
  .who .dim {
    grid-row: 2;
    font-size: var(--text-md);
  }
  .count {
    grid-area: 1 / 2 / 3;
    color: var(--pin-normal);
  }
  .count.bk {
    color: var(--pin-none);
  }
  .count :global(svg) {
    vertical-align: -0.12em;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .panels {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: var(--space-3);
    padding: 0 var(--space-3);
  }
  section {
    flex: 1;
    min-width: 0;
    background: var(--bg-panel);
    border-radius: var(--radius-card);
    overflow: hidden;
  }
  /* Everyone's bars take the room they need, up to half; then they scroll.
     The graph has the rest. */
  .tracker {
    display: flex;
    flex-direction: column;
  }
  .tracker > :global(.overview) {
    flex: 0 1 auto;
    height: auto;
    min-height: 0;
    max-height: 50%;
  }
  .chart {
    flex: 1;
    min-height: 0;
    border-top: 1px solid var(--border);
  }
  nav {
    flex: none;
    display: flex;
    padding: var(--space-2) var(--space-3) calc(var(--space-2) + env(safe-area-inset-bottom));
    gap: var(--space-2);
  }
  nav button {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    min-height: 2.9rem;
    background: none;
    color: var(--text-dim);
  }
  nav button[aria-current] {
    background: var(--bg-selected);
    color: var(--text);
  }
  section.off {
    display: none;
  }
  /* Under the panel it switches. */
  nav.half {
    margin-left: 50%;
  }
  nav.third {
    margin-left: 66.6%;
  }
  /* Five across a phone: the name goes under the icon. */
  @media (width < 40rem) {
    nav button {
      flex-direction: column;
      gap: 2px;
      padding-inline: 0;
      font-size: var(--text-sm);
      white-space: nowrap;
    }
  }
  .panels:last-child {
    padding-bottom: var(--space-3);
  }
</style>
