<script lang="ts">
  import { onMount } from "svelte";
  import type { DockviewApi } from "dockview-core";
  import Dock from "$lib/Dock.svelte";
  import TopBar from "$lib/TopBar.svelte";
  import Party from "$lib/ui/Party.svelte";
  import ContextMenu from "$lib/ui/ContextMenu.svelte";
  import WindowButtons from "$lib/ui/WindowButtons.svelte";
  import { dragWindow } from "$lib/window";
  import PackDrop from "$lib/pack/PackDrop.svelte";
  import { addPanel, findPanel } from "$lib/panels";
  import { backend, type SessionInfo, type Settings } from "$lib/backend";
  import { ap } from "$lib/ap/store.svelte";
  import { pack } from "$lib/pack/store.svelte";
  import { ut } from "$lib/ut/store.svelte";
  import { opens } from "$lib/ut/opens.svelte";
  import { shell } from "$lib/shell.svelte";
  import { updates } from "$lib/updates.svelte";
  import "$lib/theme.css";
  import "$lib/ui.css";

  let session: SessionInfo | null = $state(null);
  let error: string | null = $state(null);
  let dock: Dock | undefined = $state();
  let api: DockviewApi | undefined;

  async function run<T>(f: () => Promise<T>): Promise<T | undefined> {
    try {
      error = null;
      return await f();
    } catch (e) {
      error = String(e);
      return undefined;
    }
  }

  async function saveSettings(settings: Settings) {
    if (!session) return;
    session = { ...session, settings };
    await run(() => backend.saveSettings(settings));
  }

  /** Packs are remembered by their game's name, as the slots report it. */
  const gameKey = (game: string) => game.trim().toLowerCase();

  async function choosePack(choice: { path: string; variant: string } | null) {
    if (!session) return;
    if (choice) {
      const saved = await pack.open(choice.path, choice.variant);
      if (!saved) return;
      const game = pack.view?.info.game_name ?? "";
      const packs_by_game = game.trim()
        ? { ...session.settings.packs_by_game, [gameKey(game)]: saved }
        : session.settings.packs_by_game;
      await saveSettings({ ...session.settings, pack: saved, packs_by_game });
    } else {
      await run(() => pack.close());
      await saveSettings({ ...session.settings, pack: null });
    }
  }

  shell.openPack = choosePack;

  // When one of your slots connects and the open pack is for none of the
  // connected games, reopen the pack last used for that slot's game.
  const myGames = $derived(
    ap.connected
      .filter((s) => s.me && s.game)
      .map((s) => s.game!)
      .join("\n"),
  );
  /** Packs already reopened this way, so a pack that fails to load is not
   *  tried again and again. */
  const reopened = new Set<string>();
  $effect(() => {
    const games = myGames.split("\n").filter(Boolean);
    if (!session || pack.loading || games.length === 0) return;
    const open = gameKey(pack.view?.info.game_name ?? "");
    const playing = ap.connected.map((s) => gameKey(s.game ?? ""));
    if (open && playing.includes(open)) return;
    const choice = games.map((g) => session!.settings.packs_by_game[gameKey(g)]).find(Boolean);
    if (!choice) return;
    const key = `${myGames}\n${choice.path}\n${choice.variant}`;
    if (reopened.has(key)) return;
    reopened.add(key);
    void choosePack(choice);
  });

  onMount(() => {
    run(async () => {
      session = await backend.getSession();
      await pack.listen();
      await pack.show(session.settings.pack ?? null);
    });
    run(() => ap.start());
    run(() => ut.start());
    opens.start();
    run(() => updates.start());
  });
</script>

<ContextMenu />
<Party />
<div class="app">
  {#if session}
    <TopBar
      {session}
      {error}
      onaddpanel={(id) => api && addPanel(api, id)}
      ispanelopen={(id) => !!api && !!findPanel(api, id)}
      onresetlayout={() => run(() => dock!.resetLayout())}
      onsettings={saveSettings}
      onpack={choosePack}
    />
    <Dock bind:this={dock} onready={(a) => (api = a)} />
    <PackDrop onopen={choosePack} />
  {:else}
    <!-- No top bar yet, or ever if starting failed: still a way to move and
         close the window. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="bare-bar" onmousedown={dragWindow}><WindowButtons /></div>
    {#if error}<p class="fatal">Brigantine could not start: {error}</p>{/if}
  {/if}
</div>

<style>
  .app {
    height: 100vh;
    display: flex;
    flex-direction: column;
  }
  .bare-bar {
    display: flex;
    justify-content: flex-end;
    min-height: 1.5rem;
    padding: var(--space-2) var(--space-3);
  }
  .fatal {
    margin: var(--space-6);
    color: var(--danger);
  }
</style>
