<script lang="ts">
  // Hosts the dockview layout: panels can be dragged, split, tabbed and
  // floated, and the layout is saved to the active profile.
  import { onMount, mount, unmount } from "svelte";
  import {
    createDockview,
    themeAbyssSpaced,
    type DockviewApi,
    type IContentRenderer,
    type SerializedDockview,
  } from "dockview-core";
  import { panelById, applyDefaultLayout } from "./panels";
  import { backend, type Layout } from "./backend";

  let { onready }: { onready: (api: DockviewApi) => void } = $props();

  let host: HTMLDivElement;
  let api: DockviewApi | undefined;
  /** Suppresses saving while a layout is being loaded. */
  let loading = false;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  function renderer(component: string): IContentRenderer {
    const element = document.createElement("div");
    element.className = "panel-host";
    let instance: Record<string, unknown> | undefined;
    return {
      element,
      init({ api, containerApi, params }) {
        const def = panelById.get(component);
        if (def) instance = mount(def.component, { target: element, props: { def, dock: { api, container: containerApi, params } } });
        else element.textContent = `Unknown panel "${component}"`;
      },
      dispose() {
        if (instance) unmount(instance);
      },
    };
  }

  function scheduleSave() {
    if (loading || !api) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      if (api) backend.saveLayout(api.toJSON() as unknown as Layout).catch(console.error);
    }, 400);
  }

  /** Loads the active profile's layout, or the default one. */
  export async function loadLayout() {
    if (!api) return;
    clearTimeout(saveTimer);
    loading = true;
    try {
      const saved = await backend.loadLayout();
      if (saved) {
        try {
          api.fromJSON(saved as unknown as SerializedDockview);
        } catch (e) {
          console.warn("Saved layout could not be restored; using the default", e);
          applyDefaultLayout(api);
        }
      } else {
        applyDefaultLayout(api);
      }
    } finally {
      loading = false;
    }
  }

  export async function resetLayout() {
    if (!api) return;
    await backend.resetLayout();
    loading = true;
    try {
      applyDefaultLayout(api);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    api = createDockview(host, {
      // Rounded cards with a small gap between them (theme.css styles it).
      theme: { ...themeAbyssSpaced, name: "harbor", gap: 6 },
      createComponent: ({ name }) => renderer(name),
    });
    const sub = api.onDidLayoutChange(scheduleSave);
    loadLayout().then(() => api && onready(api));
    return () => {
      // Flush a pending save so closing right after a change keeps it.
      if (saveTimer && api) {
        clearTimeout(saveTimer);
        backend.saveLayout(api.toJSON() as unknown as Layout).catch(console.error);
      }
      sub.dispose();
      api?.dispose();
    };
  });
</script>

<div class="dock"><div class="host" bind:this={host}></div></div>

<style>
  /* The page shows round the cards: a margin on the sides and bottom. */
  .dock {
    flex: 1;
    min-height: 0;
    margin: 0 6px 6px;
  }
  /* Dockview lays out in whole pixels, rounding up what it measures; with a
     fraction to spare, the bottom and right edges would be cut off. */
  .host {
    width: round(down, 100%, 1px);
    height: round(down, 100%, 1px);
  }
  .dock :global(.panel-host) {
    height: 100%;
    background: var(--bg-panel);
  }
</style>
