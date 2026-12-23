<script lang="ts">
  // The relay's admin page: sign in, then one tab per subject.
  import { onMount } from "svelte";
  import Logo from "../lib/ui/Logo.svelte";
  import SignIn from "./SignIn.svelte";
  import RoomTab from "./RoomTab.svelte";
  import DiscordTab from "./DiscordTab.svelte";
  import LogicTab from "./LogicTab.svelte";
  import HistoryTab from "./HistoryTab.svelte";
  import SettingsTab from "./SettingsTab.svelte";
  import { admin } from "./api.svelte";

  const TABS = { room: ["Room", RoomTab], discord: ["Discord", DiscordTab], logic: ["Logic", LogicTab], history: ["History", HistoryTab], settings: ["Settings", SettingsTab] } as const;
  type Tab = keyof typeof TABS;
  const fromHash = (): Tab => (location.hash.slice(1) in TABS ? (location.hash.slice(1) as Tab) : "room");
  let tab: Tab = $state(fromHash());
  let error = $state("");

  onMount(() => {
    admin.start().then(
      () => void (admin.signedIn && admin.refresh()),
      (e) => (error = e.message),
    );
    const t = setInterval(() => admin.signedIn && !document.hidden && admin.refresh(), 2000);
    return () => clearInterval(t);
  });

  const Shown = $derived(TABS[tab][1]);
</script>

<svelte:window onhashchange={() => (tab = fromHash())} />

<header>
  <span class="mark"><Logo size={24} /><span>Brigantine<span class="relay">Relay</span></span></span>
  {#if admin.signedIn}
    <nav>
      {#each Object.entries(TABS) as [id, [name]] (id)}
        <a href="#{id}" aria-current={tab === id ? "page" : undefined}>{name}</a>
      {/each}
    </nav>
    <button onclick={() => admin.leave()}>Sign out</button>
  {/if}
</header>

<main>
  {#if admin.lost}<p class="bad" role="alert">Can't reach the relay. Trying again…</p>{/if}
  {#if error}
    <p class="bad">{error}</p>
  {:else if admin.signedIn === false}
    <SignIn />
  {:else if admin.state}
    <Shown s={admin.state} />
  {/if}
</main>

<style>
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3) var(--space-5);
    max-width: 60rem;
    margin: 0 auto;
    padding: var(--space-5);
    box-sizing: border-box;
  }
  .mark {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--accent);
    font-family: var(--font-serif);
    font-size: 1.15rem;
    font-weight: 700;
    white-space: nowrap;
  }
  .relay {
    color: var(--text-dim);
    font-weight: 400;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    flex: 1;
    gap: var(--space-1);
  }
  nav a {
    padding: var(--space-2) var(--space-4);
    border-radius: var(--radius);
    color: var(--text-dim);
    font-family: var(--font-serif);
    font-size: var(--text-md);
    text-decoration: none;
  }
  nav a:hover {
    background: var(--bg-hover);
  }
  nav a[aria-current] {
    background: var(--bg-selected);
    color: var(--text);
  }
  /* On a phone the tabs get a line of their own. */
  @media (max-width: 46rem) {
    header {
      justify-content: space-between;
    }
    nav {
      order: 1;
      flex-basis: 100%;
      margin: 0 calc(-1 * var(--space-3));
    }
    nav a {
      padding: var(--space-2) var(--space-3);
    }
  }
  header button {
    font-size: var(--text-md);
  }
  main {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-width: 60rem;
    margin: 0 auto;
    padding: 0 var(--space-5) var(--space-6);
    box-sizing: border-box;
  }
</style>
