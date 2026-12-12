<script lang="ts">
  import { onMount } from "svelte";
  import type { DockviewApi } from "dockview-core";
  import Dock from "$lib/Dock.svelte";
  import TopBar from "$lib/TopBar.svelte";
  import PackDrop from "$lib/pack/PackDrop.svelte";
  import { addPanel } from "$lib/panels";
  import { backend, type SessionInfo, type Settings } from "$lib/backend";
  import { ap } from "$lib/ap/store.svelte";
  import { pack } from "$lib/pack/store.svelte";
  import { ut } from "$lib/ut/store.svelte";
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

  async function switchProfile(name: string) {
    const next = await run(() => backend.switchProfile(name));
    if (next) {
      session = next;
      await dock?.loadLayout();
      await run(() => pack.show(next.settings.pack ?? null));
    }
  }

  async function createProfile(name: string, forkFrom: string | undefined) {
    if (await run(() => backend.createProfile(name, forkFrom))) await switchProfile(name);
  }

  async function deleteProfile(name: string) {
    if (!confirm(`Delete profile "${name}"? Its settings and layout are removed and cannot be recovered.`)) return;
    const next = await run(() => backend.deleteProfile(name));
    if (next) session = next;
  }

  async function saveSettings(settings: Settings) {
    if (!session) return;
    session = { ...session, settings };
    await run(() => backend.saveSettings(settings));
  }

  async function choosePack(choice: { path: string; variant: string } | null) {
    if (!session) return;
    if (choice) {
      const saved = await pack.open(choice.path, choice.variant);
      if (saved) await saveSettings({ ...session.settings, pack: saved });
    } else {
      await run(() => pack.close());
      await saveSettings({ ...session.settings, pack: null });
    }
  }

  onMount(() => {
    run(async () => {
      session = await backend.getSession();
      await pack.listen();
      await pack.show(session.settings.pack ?? null);
    });
    run(() => ap.start());
    run(() => ut.start());
  });
</script>

<div class="app">
  {#if session}
    <TopBar
      {session}
      {error}
      onaddpanel={(id) => api && addPanel(api, id)}
      onresetlayout={() => run(() => dock!.resetLayout())}
      onswitch={switchProfile}
      oncreate={createProfile}
      ondelete={deleteProfile}
      onsettings={saveSettings}
      onpack={choosePack}
    />
    <Dock bind:this={dock} onready={(a) => (api = a)} />
    <PackDrop onopen={choosePack} />
  {:else if error}
    <p class="fatal">Brigantine could not start: {error}</p>
  {/if}
</div>

<style>
  .app {
    height: 100vh;
    display: flex;
    flex-direction: column;
  }
  .fatal {
    margin: var(--space-6);
    color: var(--danger);
  }
</style>
