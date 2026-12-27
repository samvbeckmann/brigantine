<script lang="ts">
  // The Pack menu: the open pack and its settings, then the others to open.
  // Packs for the games being played come first.
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import { ap } from "../ap/store.svelte";
  import { shell } from "../shell.svelte";
  import Select from "../ui/Select.svelte";
  import { pack } from "./store.svelte";
  import type { LogicSource, PackInfo } from "./types";

  let { onpack }: { onpack: (choice: { path: string; variant: string } | null) => void } = $props();

  const view = $derived(pack.view);
  const variant = $derived(view?.info.variants.find((v) => v.uid === view.variant)?.display_name);
  const bound = $derived(ap.slots.find((s) => s.id === pack.bound));

  const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
  const forMe = (p: PackInfo) => !!p.game_name && ap.slots.some((s) => s.game && same(p.game_name, s.game));
  const groups = $derived.by(() => {
    const all = pack.library?.packs ?? [];
    const mine = all.filter(forMe);
    const rest = all.filter((p) => !forMe(p));
    return mine.length ? [{ title: "For your games", packs: mine }, { title: "Other packs", packs: rest }] : [{ title: "Your packs", packs: rest }];
  });

  /** The pack whose versions are listed. */
  let unfolded: string | null = $state(null);
  const isOpen = (p: PackInfo) => view?.info.path === p.path;

  /** Why the map isn't colored by Universal Tracker, when it could be. */
  const logicNote = $derived.by(() => {
    const l = pack.logic;
    if (!l || l.source === "pack") return null;
    if (l.active === "ut") return l.source === "auto" ? "Using Universal Tracker" : null;
    return l.mapped_locations ? "Using the pack's rules until Universal Tracker is ready" : "Using the pack's rules, as this pack doesn't work with Universal Tracker";
  });

  let files: HTMLInputElement | undefined = $state();
</script>

<div class="menu sheet packs" role="group" aria-label="Pack">
  {#if view}
    <section>
      <div class="sheet-title">
        <span class="sheet-name">{view.info.name}</span>
        <span class="dim version">{view.info.version}</span>
      </div>
      {#if variant}<div class="dim">{variant}</div>{/if}
      {#if view.warnings.length}
        <details>
          <summary>{view.warnings.length} problem{view.warnings.length === 1 ? "" : "s"} loading it</summary>
          <ul>{#each view.warnings as w, i (i)}<li>{w}</li>{/each}</ul>
        </details>
      {/if}
    </section>
    <div class="settings">
      <span>Slot</span>
      <Select
        label="Slot"
        value={pack.choice}
        options={[
          { value: null as number | null, label: pack.choice === null && bound ? `Automatic (${bound.name})` : "Automatic" },
          ...ap.slots.map((s) => ({ value: s.id as number | null, label: s.name, title: s.game ?? undefined })),
        ]}
        onchange={(v) => pack.bind(v)}
      />
      {#if !bound}<p class="dim">Connect a slot{view.info.game_name ? ` playing ${view.info.game_name}` : ""} to fill in the map.</p>{/if}
      <span>Logic</span>
      <Select
        label="Logic"
        value={(pack.logic?.source ?? "auto") as LogicSource}
        options={[
          { value: "auto" as LogicSource, label: "Automatic" },
          { value: "ut" as LogicSource, label: "Universal Tracker" },
          { value: "pack" as LogicSource, label: "Pack's rules" },
        ]}
        onchange={(v) => pack.setLogic(v)}
      />
      {#if logicNote}<p class="dim">{logicNote}</p>{/if}
    </div>
  {/if}

  {#if pack.error}<p class="bad-text">{pack.error}</p>{/if}

  <div class="list">
    {#if !pack.library}
      <p class="dim">Looking for packs…</p>
    {:else if !pack.library.packs.length}
      <p class="dim">You don't have any packs yet. A PopTracker pack adds a map and items for a game.</p>
    {:else}
      {#each groups as g (g.title)}
        {#if g.packs.length}
          <h3>{g.title}</h3>
          {#each g.packs as p (p.path)}
            {@const many = p.variants.length > 1}
            <button
              class="pack"
              class:current={isOpen(p)}
              title={p.path}
              aria-expanded={many ? unfolded === p.path : undefined}
              onclick={() => (many ? (unfolded = unfolded === p.path ? null : p.path) : onpack({ path: p.path, variant: p.variants[0].uid }))}
              disabled={!p.variants.length}
            >
              <span class="name">{p.name}</span>
              {#if isOpen(p)}<Check size={14} aria-label="Open" />{/if}
              {#if many}<span class="dim">{p.variants.length}</span><ChevronDown class="chevron" size={14} aria-hidden="true" />{/if}
            </button>
            {#if many && unfolded === p.path}
              <div class="variants">
                {#each p.variants as v (v.uid)}
                  {@const on = isOpen(p) && view?.variant === v.uid}
                  <button class="pack" class:current={on} onclick={() => onpack({ path: p.path, variant: v.uid })}>
                    <span class="name">{v.display_name}</span>{#if on}<Check size={14} aria-label="Open" />{/if}
                  </button>
                {/each}
              </div>
            {/if}
          {/each}
        {/if}
      {/each}
    {/if}
    {#each pack.library?.broken ?? [] as b (b.path)}
      <p class="bad-text" title={b.error}>Can't read {b.path.split(/[\\/]/).pop()}</p>
    {/each}
  </div>

  <div class="sheet-actions">
    <button onclick={() => files?.click()} title="A PopTracker pack's .zip. You can also drop it anywhere on the window."><Plus size={14} aria-hidden="true" /> Add a pack</button>
    <input bind:this={files} type="file" accept=".zip" multiple hidden onchange={(e) => { shell.addPacks([...(e.currentTarget.files ?? [])]); e.currentTarget.value = ""; }} />
    {#if view}
      <button class="end" onclick={() => onpack(null)}><X size={14} aria-hidden="true" /> Close pack</button>
    {/if}
  </div>
</div>

<style>
  .packs {
    right: 0;
    width: min(22rem, calc(100vw - 16px));
    max-height: calc(100vh - 4.5rem);
  }
  /* The list scrolls; the open pack and the buttons stay put. */
  .packs > :global(*) {
    flex-shrink: 0;
  }
  .packs > .list {
    flex: 0 1 auto;
    min-height: 7rem;
    overflow-y: auto;
    padding: var(--space-2) calc(var(--space-4) - var(--space-3));
  }
  .version {
    flex-shrink: 0;
    font-size: var(--text-sm);
  }
  .list p {
    padding: var(--space-1) var(--space-3);
  }
  .bad-text {
    color: var(--danger);
  }
  details {
    margin-top: var(--space-2);
    color: var(--text-dim);
  }
  summary {
    cursor: pointer;
  }
  details ul {
    max-height: 10rem;
    margin: var(--space-2) 0 0;
    padding-left: var(--space-5);
    overflow: auto;
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
  .settings {
    display: grid;
    grid-template-columns: auto minmax(0, 13rem);
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2) var(--space-3);
  }
  .settings > p {
    grid-column: 1 / -1;
    font-size: var(--text-sm);
  }
  .settings > :global(.select) {
    width: 100%;
  }
  h3 {
    margin: 0;
    padding: var(--space-2) var(--space-3) var(--space-1);
    color: var(--text-dim);
    font: inherit;
    font-size: var(--text-sm);
  }
  .pack {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    background: none;
    text-align: left;
  }
  .pack:not(:disabled):hover {
    background: var(--bg-float-hover);
  }
  .pack .name {
    flex: 1;
    min-width: 0;
  }
  .pack.current,
  .pack.current > :global(svg:not(.chevron)) {
    color: var(--accent);
  }
  .pack > :global(.chevron) {
    color: var(--text-dim);
  }
  .variants {
    margin-left: var(--space-3);
    padding-left: var(--space-2);
    border-left: 1px solid var(--border-strong);
  }
</style>
