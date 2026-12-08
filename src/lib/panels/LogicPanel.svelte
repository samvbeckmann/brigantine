<script lang="ts">
  // Universal Tracker's view of one slot: the unchecked locations it can
  // reach now, grouped by region, with sequence breaks marked.
  import { ap } from "../ap/store.svelte";
  import { pack } from "../pack/store.svelte";
  import { ut } from "../ut/store.svelte";
  import type { UtLocation } from "../ut/types";
  import Explain from "../ut/Explain.svelte";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();

  let picked: number | null = $state(null);
  let filter = $state("");
  let showBreaks = $state(true);
  let showOut = $state(false);
  /** The location whose explanation is open. */
  let explaining: number | null = $state(null);
  let collapsed: Record<string, boolean> = $state({});

  // The slot shown: the user's pick, else the slot the pack tracks, else
  // the first connected one.
  const slotId = $derived.by(() => {
    const ids = ap.connected.map((s) => s.id);
    if (picked !== null && ids.includes(picked)) return picked;
    if (pack.bound !== null && ids.includes(pack.bound)) return pack.bound;
    return ids[0] ?? null;
  });
  const result = $derived(slotId === null ? null : (ut.slots[String(slotId)] ?? null));
  const status = $derived(ut.status);

  const groups = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const m = new Map<string, Entry[]>();
    const all: Entry[] = [
      ...(result?.locations ?? []).map((l) => ({ ...l, out: false })),
      ...(showOut ? (result?.out_of_logic ?? []) : []).map((l) => ({ ...l, out: true })),
    ];
    for (const l of all) {
      if (l.glitched && !showBreaks) continue;
      if (needle && !l.name.toLowerCase().includes(needle) && !l.region.toLowerCase().includes(needle)) continue;
      const key = l.region || "(no region)";
      const list = m.get(key);
      if (list) list.push(l);
      else m.set(key, [l]);
    }
    // In logic first, then sequence breaks, then out of logic; regions
    // with something in logic before those without.
    const order = (l: Entry) => (l.out ? 2 : l.glitched ? 1 : 0);
    return [...m.entries()]
      .map(([region, list]) => ({
        region,
        list: list.sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name)),
        inLogic: list.filter((l) => !l.glitched && !l.out).length,
        reachable: list.filter((l) => !l.out).length,
      }))
      .sort((a, b) => Number(!a.reachable) - Number(!b.reachable) || a.region.localeCompare(b.region));
  });
  type Entry = UtLocation & { out: boolean };

  /** A location's name without its region in front, when it repeats it. */
  function short(l: UtLocation): string {
    for (const sep of [": ", " - "]) {
      const p = l.region + sep;
      if (l.region && l.name.startsWith(p) && l.name.length > p.length) return l.name.slice(p.length);
    }
    return l.name;
  }

  const counts = $derived.by(() => {
    const ls = result?.locations ?? [];
    const breaks = ls.filter((l) => l.glitched).length;
    return { inLogic: ls.length - breaks, breaks, out: result?.out_of_logic?.length ?? 0 };
  });
</script>

<div class="logic">
  <div class="toolbar">
    <select
      aria-label="Slot"
      value={slotId === null ? "" : String(slotId)}
      onchange={(e) => (picked = Number((e.currentTarget as HTMLSelectElement).value))}
      disabled={!ap.connected.length}
    >
      {#each ap.connected as s (s.id)}
        <option value={String(s.id)}>{s.name}{s.game ? ` — ${s.game}` : ""}</option>
      {:else}
        <option value="">No connected slot</option>
      {/each}
    </select>
    <input placeholder="Filter" bind:value={filter} aria-label="Filter locations" />
    <label title="Locations reachable only with glitched or out-of-logic tricks"><input type="checkbox" bind:checked={showBreaks} /> Breaks</label>
    <label title="Also list unchecked locations that are not in logic"><input type="checkbox" bind:checked={showOut} /> Out of logic</label>
  </div>

  {#if status && (status.state !== "ready" || status.bridge !== "current")}
    <div class="status">
      {#if !status.ap_dir}
        <p>No Archipelago install found. Set its folder under Panels ▸ Archipelago folder.</p>
      {:else if !status.ut_installed}
        <p>Universal Tracker is not installed in {status.ap_dir}. Add <code>tracker.apworld</code> to its <code>custom_worlds</code> folder, then retry.</p>
        <button onclick={() => ut.refresh()}>Retry</button>
      {:else if status.bridge === "missing"}
        <p>Brigantine needs its bridge world in Archipelago to ask Universal Tracker for logic. This adds one file, <code>brigantine_bridge.apworld</code>, to <code>{status.ap_dir}\custom_worlds</code>.</p>
        <button onclick={() => ut.installBridge()}>Install bridge</button>
      {:else if status.bridge === "outdated"}
        <p>The bridge world in Archipelago is from another version of Brigantine.</p>
        <button onclick={() => ut.installBridge()}>Update bridge</button>
      {:else if status.state === "starting"}
        <p class="dim">Starting Universal Tracker…</p>
      {:else if status.state === "failed"}
        <p class="error">{status.error ?? "Universal Tracker stopped."}</p>
        <button onclick={() => ut.restart()}>Retry</button>
      {:else if status.state === "stopped"}
        <p class="dim">Universal Tracker starts when a slot connects.</p>
        {#if ap.connected.length}<button onclick={() => ut.restart()}>Start</button>{/if}
      {/if}
    </div>
  {/if}
  {#if ut.error}<p class="error pad">{ut.error}</p>{/if}

  {#if result && !result.ok}
    <div class="status">
      <p class="error">{result.error ?? "Universal Tracker could not track this slot."}</p>
      {#if result.needs_yaml}
        <p class="dim">This game needs the slot's YAML in Archipelago's <code>Players</code> folder for Universal Tracker to rebuild the world.</p>
      {/if}
      {#if result.detail}
        <details><summary>Details</summary><pre>{result.detail}</pre></details>
      {/if}
      <button onclick={() => ut.refresh()}>Retry</button>
    </div>
  {/if}

  {#if result?.ok}
    <div class="summary">
      <span class="normal">{counts.inLogic} in logic</span>
      {#if counts.breaks}<span class="break">{counts.breaks} sequence break{counts.breaks === 1 ? "" : "s"}</span>{/if}
      {#if counts.out}<span class="none">{counts.out} out of logic</span>{/if}
      {#if result.unconnected.length}<span class="dim">{result.unconnected.length} unconnected entrance{result.unconnected.length === 1 ? "" : "s"}</span>{/if}
    </div>
  {/if}

  <div class="scroll">
    {#each groups as g (g.region)}
      <section>
        <button class="region" aria-expanded={!collapsed[g.region]} onclick={() => (collapsed[g.region] = !collapsed[g.region])}>
          <span class="caret">{collapsed[g.region] ? "▸" : "▾"}</span>
          <span class="name">{g.region}</span>
          <span class="n">{g.inLogic}{g.reachable > g.inLogic ? ` + ${g.reachable - g.inLogic}` : ""}{g.list.length > g.reachable ? ` / ${g.list.length}` : ""}</span>
        </button>
        {#if !collapsed[g.region]}
          <ul>
            {#each g.list as l (l.id)}
              <li class:break={l.glitched} class:out={l.out} class:excluded={l.excluded}>
                <button
                  class="loc"
                  aria-expanded={explaining === l.id}
                  title={(l.excluded ? "Excluded: will not hold progression. " : "") + "Click to see why it is " + (l.out ? "not " : "") + "in logic."}
                  onclick={() => (explaining = explaining === l.id ? null : l.id)}
                >{#if l.hinted}<span class="star" title="Hinted">★</span>{/if}{short(l)}</button>
                {#if explaining === l.id && slotId !== null}<Explain slot={slotId} location={l.id} />{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else}
      {#if result?.ok}
        <p class="empty">{filter ? "Nothing matches." : "Nothing in logic right now."}</p>
      {:else if !ap.connected.length}
        <p class="empty">Connect a slot to see what is in logic.</p>
      {:else if !result && status?.state === "ready"}
        <p class="empty">Working out logic…</p>
      {/if}
    {/each}
  </div>
</div>

<style>
  .logic {
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: 0.85rem;
  }
  .toolbar {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    padding: 0.3rem 0.4rem;
    border-bottom: 1px solid var(--border);
  }
  .toolbar select {
    max-width: 45%;
  }
  .toolbar input[placeholder] {
    flex: 1;
    min-width: 0;
  }
  .toolbar label {
    display: flex;
    gap: 0.25rem;
    align-items: center;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .status {
    padding: 0.4rem 0.6rem;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.4rem;
  }
  .status p {
    margin: 0;
  }
  pre {
    max-height: 12rem;
    overflow: auto;
    font-size: 0.75rem;
    white-space: pre-wrap;
  }
  .summary {
    display: flex;
    gap: 0.8rem;
    padding: 0.25rem 0.6rem;
    border-bottom: 1px solid var(--border);
  }
  .normal {
    color: var(--pin-normal);
  }
  .break {
    color: var(--pin-sequence);
  }
  .dim {
    color: var(--text-dim);
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .region {
    display: flex;
    width: 100%;
    gap: 0.35rem;
    align-items: center;
    border: none;
    border-radius: 0;
    background: var(--bg-bar);
    padding: 0.2rem 0.5rem;
    font-weight: 600;
    text-align: left;
    position: sticky;
    top: 0;
  }
  .region .name {
    flex: 1;
  }
  .region .n,
  .caret {
    color: var(--text-dim);
    font-weight: normal;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0.1rem 0 0.3rem 1.4rem;
  }
  li {
    padding: 0.08rem 0;
  }
  li.excluded .loc {
    opacity: 0.55;
  }
  li.break .loc {
    color: var(--pin-sequence);
  }
  li.out .loc {
    color: var(--text-dim);
  }
  .loc {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .loc:hover {
    text-decoration: underline;
  }
  .none {
    color: var(--pin-none);
  }
  .star {
    color: var(--pin-partial);
    margin-right: 0.25rem;
  }
  .empty {
    text-align: center;
    color: var(--text-dim);
    padding: 2rem;
  }
  .error {
    color: var(--danger);
    margin: 0;
  }
  .pad {
    padding: 0.3rem 0.6rem;
  }
</style>
