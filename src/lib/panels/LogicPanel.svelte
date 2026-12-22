<script lang="ts">
  // One slot's unchecked locations that are in logic now, grouped by
  // region, with sequence breaks marked. It uses the same logic as the map:
  // Universal Tracker's, or the pack's own rules when the map is colored
  // by them (for the slot the pack tracks).
  import { SvelteSet } from "svelte/reactivity";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import InLogicIcon from "@lucide/svelte/icons/circle-check";
  import BreakIcon from "@lucide/svelte/icons/circle-exclamation-point";
  import OutIcon from "@lucide/svelte/icons/ban";
  import ExcludedIcon from "@lucide/svelte/icons/package-x";
  import GoalIcon from "@lucide/svelte/icons/trophy";
  import SkipIcon from "@lucide/svelte/icons/circle-chevron-right";
  import UndoIcon from "@lucide/svelte/icons/undo-2";
  import { skips } from "../skips.svelte";
  import OptionsMenu from "../ui/OptionsMenu.svelte";
  import FilterCards from "../ui/FilterCards.svelte";
  import Count from "../ui/Count.svelte";
  import { ap } from "../ap/store.svelte";
  import { pack } from "../pack/store.svelte";
  import { packClient } from "../pack/client";
  import { Level, type PackLocationLevels } from "../pack/types";
  import PackExplain from "../pack/PackExplain.svelte";
  import { ut } from "../ut/store.svelte";
  import type { UtLocation } from "../ut/types";
  import Explain from "../ut/Explain.svelte";
  import HintNote from "../ap/HintNote.svelte";
  import AskHint from "../ap/AskHint.svelte";
  import { prefs } from "../prefs.svelte";
  import Select from "../ui/Select.svelte";
  import StateIcon from "../ui/StateIcon.svelte";
  import type { PanelDef } from "../panels";
  import type { HintView } from "../ap/types";

  let { def: _def }: { def: PanelDef } = $props();

  let picked: number | null = $state(null);
  let filter = $state("");
  let showBreaks = $state(true);
  let showOut = $state(false);
  /** Also list checked locations, grayed and struck through as on the map. */
  let showChecked = $state(false);
  /** List checks the user skipped, grayed with the skip mark. */
  let showSkipped = $state(true);
  /** The location whose explanation is open. */
  // Open rows: any number can be open at once.
  const explaining = new SvelteSet<number>();
  /** Whether opening a row would show anything: its hint, a note, why it is
   *  not in logic, or the button to ask for a hint. Rows with nothing to
   *  show are not clickable. */
  function hasDetails(l: { id: number; excluded?: boolean; glitched?: boolean; out?: boolean; hinted?: boolean; done?: boolean }): boolean {
    if (slotId === null) return false;
    return (
      hintAt.has(l.id) ||
      !!l.excluded ||
      diffs.has(l.id) ||
      !!l.glitched ||
      !!l.out ||
      (!l.hinted && !l.done && !!slotView && prefs.askHints)
    );
  }
  let collapsed: Record<string, boolean> = $state({});
  /** Lists only the locations where the pack and Universal Tracker disagree. */
  let onlyDiff = $state(false);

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

  /** Whether the map is colored by the pack's rules for this slot. */
  const packMode = $derived(slotId !== null && slotId === pack.bound && pack.logic?.active === "pack");
  /** Whether both logics can be had for this slot, to compare them. */
  const canCompare = $derived(
    slotId !== null && slotId === pack.bound && !!result?.ok && (pack.logic?.mapped_locations ?? 0) > 0,
  );
  let packLocs: PackLocationLevels | null = $state(null);
  $effect(() => {
    if (!packMode && !canCompare) {
      packLocs = null;
      return;
    }
    // Ask again whenever the pack's state changes.
    void pack.levels;
    void pack.items;
    void result;
    void pack.sections;
    void pack.highlights;
    let stale = false;
    packClient.locationLevels().then(
      (r) => {
        if (!stale) packLocs = r;
      },
      () => {},
    );
    return () => (stale = true);
  });

  /** Universal Tracker's standing for each unchecked location. */
  const utStand = $derived.by(() => {
    const m = new Map<number, Stand>();
    for (const l of result?.locations ?? []) m.set(l.id, l.glitched ? "break" : "in");
    for (const l of result?.out_of_logic ?? []) m.set(l.id, "out");
    return m;
  });
  /** The pack's own standing for each unchecked location it maps. */
  const packStand = $derived.by(() => {
    const m = new Map<number, Stand>();
    for (const p of packLocs?.locations ?? []) m.set(p.id, packLevelStand(p.level));
    return m;
  });
  /** Where the two logics disagree: location id → [UT's, the pack's]. */
  const rawDiffs = $derived.by(() => {
    const m = new Map<number, [Stand | null, Stand | null]>();
    if (!canCompare || !packLocs) return m;
    for (const id of new Set([...utStand.keys(), ...packStand.keys()])) {
      const u = utStand.get(id) ?? null;
      const p = packStand.get(id) ?? null;
      if (u !== p) m.set(id, [u, p]);
    }
    return m;
  });

  // A new check reaches the pack and Universal Tracker a moment apart, so
  // for that moment they disagree. Differences are shown once they last;
  // ones that go away do so at once.
  let diffs: Map<number, [Stand | null, Stand | null]> = $state.raw(new Map());
  $effect(() => {
    const d = rawDiffs;
    if (d.size === 0) {
      diffs = d;
      return;
    }
    const t = setTimeout(() => (diffs = d), 1500);
    return () => clearTimeout(t);
  });

  function packLevelStand(level: number): Stand {
    if (level === Level.SequenceBreak || level === Level.Partial) return "break";
    if (level === Level.None || level === Level.Inspect) return "out";
    return "in";
  }

  /** Every unchecked location with its standing, from the map's logic. */
  const entries = $derived.by((): Entry[] => [...marked, ...doneEntries]);
  /** Checked locations, from Universal Tracker, which knows their regions. */
  const doneEntries = $derived(
    (result?.checked ?? []).map((l): Entry => ({ ...l, glitched: false, hinted: false, out: false, done: true })),
  );
  const openEntries = $derived.by((): Entry[] => {
    const sections = new Map((packLocs?.locations ?? []).map((p) => [p.id, p.section]));
    if (!packMode) {
      return [
        ...(result?.locations ?? []).map((l) => ({ ...l, out: false, section: sections.get(l.id) })),
        // The pack's own sequence breaks stay, as on the map.
        ...(result?.out_of_logic ?? []).map((l) => {
          const brk = slotId === pack.bound && packStand.get(l.id) === "break";
          return { ...l, out: !brk, glitched: brk, section: sections.get(l.id) };
        }),
      ];
    }
    // UT, when it runs, still knows each location's region.
    const fromUt = new Map([...(result?.locations ?? []), ...(result?.out_of_logic ?? [])].map((l) => [l.id, l]));
    const list: Entry[] = (packLocs?.locations ?? []).map((p) => {
      const u = fromUt.get(p.id);
      return {
        id: p.id,
        name: p.name,
        region: u?.region || p.group,
        glitched: p.level === Level.SequenceBreak || p.level === Level.Partial,
        hinted: p.hinted || !!u?.hinted,
        excluded: !!u?.excluded,
        out: p.level === Level.None || p.level === Level.Inspect,
        section: p.section,
      };
    });
    // Locations the pack has no section for still differ, so list them
    // when looking at differences.
    if (onlyDiff) {
      for (const u of fromUt.values()) if (!packStand.has(u.id)) list.push({ ...u, glitched: false, out: true, unmapped: true });
    }
    return list;
  });
  /** The unchecked ones, with the user's skips marked. */
  const marked = $derived(openEntries.map((l) => (skips.has(slotId, l.id) ? { ...l, skipped: true } : l)));
  /** The chosen slot, while it is connected: hints are asked as it. */
  const slotView = $derived(ap.connected.find((s) => s.id === slotId) ?? null);
  /** Hints on this slot's own locations, by location id: what each holds. */
  const hintAt = $derived.by(() => {
    const m = new Map<number, HintView>();
    if (slotId === null) return m;
    for (const h of ap.hints[slotId] ?? []) if (h.finding_me) m.set(h.location_id, h);
    return m;
  });
  const ready = $derived(packMode ? packLocs !== null : !!result?.ok);

  const groups = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const m = new Map<string, Entry[]>();
    for (const l of entries) {
      if (showingDiffs) {
        if (!diffs.has(l.id)) continue;
      } else if (l.done) {
        if (!showChecked) continue;
      } else if (l.skipped) {
        if (!showSkipped) continue;
      } else {
        if (l.out && !showOut) continue;
        if (l.glitched && !showBreaks) continue;
      }
      if (needle && !l.name.toLowerCase().includes(needle) && !l.region.toLowerCase().includes(needle)) continue;
      const key = l.region || "(no region)";
      const list = m.get(key);
      if (list) list.push(l);
      else m.set(key, [l]);
    }
    // In logic first, then sequence breaks, then out of logic; regions
    // with something in logic before those without.
    const order = (l: Entry) => (l.done ? 4 : l.skipped ? 3 : l.out ? 2 : l.glitched ? 1 : 0);
    return [...m.entries()]
      .map(([region, list]) => ({
        region,
        list: list.sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name)),
        inLogic: list.filter((l) => standKind(l) === "in").length,
        reachable: list.filter((l) => standKind(l) === "in" || standKind(l) === "break").length,
        // Hinted checks still to do, whatever their standing.
        hinted: list.filter((l) => l.hinted && !l.done && !l.skipped).length,
        tally: (["in", "break", "out", "skipped", "done"] as const)
          .map((k) => ({ k, n: list.filter((l) => standKind(l) === k).length }))
          .filter((t) => t.n > 0),
      }))
      .sort((a, b) => Number(!a.reachable) - Number(!b.reachable) || a.region.localeCompare(b.region));
  });
  type Entry = UtLocation & { out: boolean; section?: number; unmapped?: boolean; done?: boolean; skipped?: boolean };
  type Stand = "in" | "break" | "out";
  const standKind = (l: Entry) => (l.done ? "done" : l.skipped ? "skipped" : l.out ? "out" : l.glitched ? "break" : "in");
  const KIND_LABEL = { in: "in logic", break: "sequence break", out: "out of logic", skipped: "skipped", done: "checked" } as const;

  // A hint mark's color by the hint's priority, as the map's pin glows.
  const HINT_MARK: Record<number, { color: string; label: string }> = {
    30: { color: "var(--hint)", label: "Hinted: priority" },
    10: { color: "var(--hint)", label: "Hinted: no priority" },
    20: { color: "var(--hint)", label: "Hinted: avoid" },
  };
  function hintMark(id: number) {
    const s = hintAt.get(id)?.status;
    return (s !== undefined && HINT_MARK[s]) || { color: "var(--hint)", label: "Hinted" };
  }
  const STAND_LABEL: Record<Stand, string> = { in: "in logic", break: "sequence break", out: "out of logic" };
  // With no disagreement left, the usual list shows again.
  const showingDiffs = $derived(onlyDiff && canCompare && diffs.size > 0);

  /** A location's name without its region in front, when it repeats it. */
  function short(l: UtLocation): string {
    for (const sep of [": ", " - "]) {
      const p = l.region + sep;
      if (l.region && l.name.startsWith(p) && l.name.length > p.length) return l.name.slice(p.length);
    }
    return l.name;
  }

  const counts = $derived.by(() => {
    // Not the unmapped extras listed only when showing differences.
    const all = marked.filter((l) => !l.unmapped);
    const list = all.filter((l) => !l.skipped);
    const out = list.filter((l) => l.out).length;
    const breaks = list.filter((l) => l.glitched && !l.out).length;
    return { inLogic: list.length - out - breaks, breaks, out, skipped: all.length - list.length };
  });

  /** The bar under the counts: every check of the slot, by standing. */
  const checkedCount = $derived(ap.connected.find((c) => c.id === slotId)?.checked ?? 0);
  const bar = $derived.by(() => {
    const s = ap.connected.find((c) => c.id === slotId);
    const total = Math.max(s?.total ?? 0, (s?.checked ?? 0) + counts.inLogic + counts.breaks + counts.out + counts.skipped);
    if (!total) return [];
    const checked = s?.checked ?? 0;
    // Unchecked locations the logic does not rate (the pack maps no
    // section to them).
    const other = total - checked - counts.inLogic - counts.breaks - counts.out - counts.skipped;
    return [
      // What is left first, by state; what is done closes the bar.
      { cls: "seg-in", n: counts.inLogic, label: "in logic" },
      { cls: "seg-break", n: counts.breaks, label: "sequence breaks" },
      { cls: "seg-out", n: counts.out, label: "out of logic" },
      { cls: "seg-other", n: other, label: "not rated by the pack" },
      { cls: "seg-skipped", n: counts.skipped, label: "skipped" },
      { cls: "seg-done", n: checked, label: "checked" },
    ]
      .filter((g) => g.n > 0)
      .map((g) => ({ ...g, pct: (100 * g.n) / total, title: `${g.n} ${g.label} (${Math.round((100 * g.n) / total)}%)` }));
  });
</script>

<!-- A row's standing as a shape as well as a color: check, !, or a ban sign.
     Excluded and hinted are marks beside it, since they combine with any. -->
{#snippet kindIcon(k: ReturnType<typeof standKind>)}
  <StateIcon kind={k} />
{/snippet}
{#snippet standIcon(l: Entry)}
  {@const k = standKind(l)}
  <span class="stand" title={KIND_LABEL[k][0].toUpperCase() + KIND_LABEL[k].slice(1)}>{@render kindIcon(k)}</span>{#if l.excluded}<span class="excl-mark" title="Excluded: will not hold progression"><ExcludedIcon size={13} /></span>{/if}
{/snippet}

<div class="logic">
  <div class="toolbar">
    <Select
      label="Slot"
      value={slotId}
      options={ap.connected.map((s) => ({ value: s.id as number | null, label: s.name, title: s.game ? `${s.name} — ${s.game}` : s.name }))}
      onchange={(v) => (picked = v)}
      disabled={!ap.connected.length}
      placeholder="No connected slot"
    />
    <OptionsMenu label="Which locations to list">
      <FilterCards
        cards={[
          { key: "breaks", kind: "break", label: "Sequence breaks", on: showBreaks, title: "Reachable only by skipping something the logic expects (the pack's optional requirements, or Universal Tracker's glitch logic)" },
          { key: "out", kind: "out", label: "Out of logic", on: showOut, title: "Also list unchecked locations that are not in logic" },
          { key: "skipped", kind: "skipped", label: "Skipped", on: showSkipped, title: "List checks you marked as skipped" },
          { key: "checked", kind: "done", label: "Checked", on: showChecked, title: "Also list locations already checked (needs Universal Tracker, which knows their regions)" },
        ]}
        onchange={(k, on) => {
          if (k === "breaks") showBreaks = on;
          else if (k === "out") showOut = on;
          else if (k === "skipped") showSkipped = on;
          else showChecked = on;
        }}
      />
    </OptionsMenu>
    <!-- On its own line, under the slot and the list's options. -->
    <input class="filter" placeholder="Filter" bind:value={filter} aria-label="Filter locations" />
  </div>

  {#if !packMode && status && (status.state !== "ready" || status.bridge !== "current")}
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

  {#if !packMode && result && !result.ok}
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

  {#if ready}
    <!-- Keyed by slot: another slot's counts appear at once, not counted to. -->
    {#key slotId}
    <div class="head">
    <div class="summary">
      {#if result?.goal}
        <span
          class="go go-{result.goal}"
          title={result.goal === "in"
            ? "Go mode: everything needed to reach your goal is in logic"
            : "Go mode with sequence breaks: your goal can be reached, but not yet in logic"}
          ><GoalIcon size={13} aria-hidden="true" /> Go Mode!</span
        >
      {/if}
      <span class="normal"><InLogicIcon size={13} aria-hidden="true" /> <Count value={counts.inLogic} /> in logic</span>
      {#if counts.breaks}<span class="break"><BreakIcon size={13} aria-hidden="true" /> <Count value={counts.breaks} /> <span class="opt">{"sequence "}</span>break{counts.breaks === 1 ? "" : "s"}</span>{/if}
      {#if counts.out}<span class="none"><OutIcon size={13} aria-hidden="true" /> <Count value={counts.out} /> out<span class="opt">{" of logic"}</span></span>{/if}
      {#if !packMode && result?.unconnected.length}<span class="dim">{result.unconnected.length} unconnected entrance{result.unconnected.length === 1 ? "" : "s"}</span>{/if}
      {#if canCompare && packLocs && diffs.size}
        <button
          class="diff-toggle"
          class:on={showingDiffs}
          aria-pressed={showingDiffs}
          title="Locations where the pack's rules and Universal Tracker disagree: usually a bug in one of them"
          onclick={() => (onlyDiff = !onlyDiff)}
        >{diffs.size} differ{diffs.size === 1 ? "s" : ""}</button>
      {/if}
      {#if packMode && pack.logic?.source === "auto"}
        <!-- Only when Auto fell back from Universal Tracker. -->
        <span
          class="dim source"
          title="Universal Tracker has no logic for this slot yet, so the pack's own rules are shown (Pack menu ▸ Logic)"
          >Using pack rules</span
        >
      {/if}
      {#if counts.skipped || checkedCount}
        <!-- Over the gray end of the bar: skipped, then checked. -->
        <span class="grays">
          {#if counts.skipped}<span class="skipped-count"><SkipIcon size={13} aria-hidden="true" /> <Count value={counts.skipped} /><span class="opt">skipped</span></span>{/if}
          {#if checkedCount}<span class="checked"><Count value={checkedCount} /> checked</span>{/if}
        </span>
      {/if}
    </div>
    {#if bar.length}
      <div class="bar" role="img" aria-label={bar.map((g) => g.title).join(", ")}>
        {#each bar as g (g.cls)}<span class={g.cls} style:width="{g.pct}%" title={g.title}></span>{/each}
      </div>
    {/if}
    </div>
    {/key}
  {/if}

  <div class="scroll">
    {#each groups as g (g.region)}
      <section>
        <button class="region" aria-expanded={!collapsed[g.region]} onclick={() => (collapsed[g.region] = !collapsed[g.region])}>
          <span class="caret"><ChevronDown size={14} /></span>
          <span class="name">{g.region}</span>
          <span class="tally">
            {#if g.hinted}<span class="t-hinted" title="{g.hinted} hinted"><HintIcon size={13} aria-hidden="true" /><span class="num">{g.hinted}</span></span>{/if}
            {#each g.tally as t (t.k)}
              <span class="t-{t.k}" title="{t.n} {KIND_LABEL[t.k]}">{@render kindIcon(t.k)}<span class="num">{t.n}</span></span>
            {/each}
          </span>
        </button>
        {#if !collapsed[g.region]}
          <ul>
            {#each g.list as l (l.id)}
              <li class:break={l.glitched} class:out={l.out} class:excluded={l.excluded} class:done={l.done} class:skipped={l.skipped}>
                {#if !l.done && slotId !== null && !l.unmapped}
                  <!-- Skip, or unskip: on the row's right, shown on hover. -->
                  <button
                    class="skip-btn"
                    title={l.skipped ? "Unskip: back to its logic state" : "Skip this check"}
                    aria-label={l.skipped ? `Unskip ${l.name}` : `Skip ${l.name}`}
                    onclick={() => skips.set(slotId!, l.id, !l.skipped)}
                  >{#if l.skipped}<UndoIcon size={14} aria-hidden="true" />{:else}<SkipIcon size={14} aria-hidden="true" />{/if}</button>
                {/if}
                {#if hasDetails(l)}
                  <button
                    class="loc"
                    aria-expanded={explaining.has(l.id)}
                    onclick={() => (explaining.has(l.id) ? explaining.delete(l.id) : explaining.add(l.id))}
                  >{@render standIcon(l)}{#if l.hinted}<span class="hint-mark" style:color={hintMark(l.id).color} title={hintMark(l.id).label}><HintIcon size={13} /></span>{/if}{short(l)}</button>
                {:else}
                  <div class="loc static">{@render standIcon(l)}{#if l.hinted}<span class="hint-mark" style:color={hintMark(l.id).color} title={hintMark(l.id).label}><HintIcon size={13} /></span>{/if}{short(l)}</div>
                {/if}
                {#if diffs.get(l.id)}
                  {@const [u, p] = diffs.get(l.id)!}
                  <span class="diff" title="The pack's rules and Universal Tracker disagree here">UT: {u ? STAND_LABEL[u] : "not listed"} · Pack: {p ? STAND_LABEL[p] : "no section"}</span>
                {/if}
                {#if explaining.has(l.id) && slotId !== null && hasDetails(l)}
                  {@const h = hintAt.get(l.id)}
                  <div class="details">
                  {#if h}
                    <HintNote hint={h} />
                  {/if}
                  {#if l.excluded}
                    <div class="note" style:--note="var(--excluded)">
                      <span class="note-head"><ExcludedIcon size={13} aria-hidden="true" /> Excluded</span>
                      <p>Will not hold progression.</p>
                    </div>
                  {/if}
                  {#if diffs.has(l.id)}
                    <!-- Both explanations, to see which logic is wrong. -->
                    <p class="explain-head">Universal Tracker</p>
                    <Explain slot={slotId} location={l.id} />
                    {#if l.section !== undefined}
                      <p class="explain-head">Pack</p>
                      <PackExplain section={l.section} />
                    {/if}
                  {:else if l.glitched || l.out}
                    <!-- Only what is not in logic needs explaining. -->
                    {#if packMode && l.section !== undefined}<PackExplain section={l.section} />{:else}<Explain slot={slotId} location={l.id} />{/if}
                  {/if}
                  {#if !l.hinted && !l.done && slotView}<AskHint slot={slotView} location={l.name} />{/if}
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else}
      {#if ready}
        <p class="empty">{filter ? "Nothing matches." : "Nothing in logic right now."}</p>
      {:else if !ap.connected.length}
        <p class="empty">Connect a slot to see what is in logic.</p>
      {:else if packMode || (!result && status?.state === "ready")}
        <p class="empty">Working out logic…</p>
      {/if}
    {/each}
  </div>
</div>

<style>
  .logic {
    container: logic / inline-size;
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: var(--text-md);
  }
  .source {
    margin-left: auto;
  }
  .grays {
    margin-left: auto;
    display: inline-flex;
    gap: var(--space-3);
    color: var(--text-dim);
  }
  .source + .grays {
    margin-left: 0;
  }
  .skipped-count {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .summary .num,
  .tally .num {
    font-weight: 600;
  }
  .toolbar {
    flex-wrap: wrap;
  }
  .toolbar .filter {
    flex: 1 0 100%;
  }
  .toolbar :global(.select) {
    flex: 0 1 12rem;
    min-width: 4.5rem;
  }

  .status {
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }
  .status p {
    margin: 0;
  }
  pre {
    max-height: 12rem;
    overflow: auto;
    font-size: var(--text-xs);
    white-space: pre-wrap;
  }
  .head {
    border-bottom: 1px solid var(--border);
  }
  .head:has(.bar) {
    border-bottom: none;
  }
  /* Each count stays whole; when the panel is narrow, whole counts wrap. */
  /* One line: in a narrow panel the counts drop words ("990 out", "1 break")
     and tighten up rather than wrap. */
  .summary {
    display: flex;
    gap: var(--space-1) var(--space-4);
    padding: var(--space-1) var(--space-3);
    overflow: hidden;
  }
  /* Keeps the space at the word's edge, which flex items would drop (and
     Svelte too, hence the {" of logic"} strings). */
  .summary .opt {
    white-space: pre;
  }
  @container logic (width < 30rem) {
    .summary {
      gap: var(--space-3);
    }
    .summary .opt {
      display: none;
    }
  }
  .summary > * {
    white-space: nowrap;
  }
  /* The counts in their states' colors; rows show theirs in the icon only. */
  .summary .normal {
    color: var(--pin-normal);
  }
  .summary .break {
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
    gap: var(--space-2);
    align-items: center;
    border: none;
    border-radius: 0;
    /* Opaque: it stays at the top while its rows scroll under it. */
    background: var(--bg-panel);
    padding: var(--space-3) var(--space-3) var(--space-1);
    /* Small spaced capitals, so the locations stay the main text. */
    font-size: var(--text-xs);
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--text);
    font-weight: 700;
    text-align: left;
    position: sticky;
    top: 0;
    /* Rows are positioned (for their skip button), so lift the header above them. */
    z-index: 1;
  }
  .region .name {
    flex: 1;
  }
  .caret {
    display: inline-flex;
    color: var(--text-dim);
    font-weight: normal;
    transition: rotate var(--motion) var(--ease-out);
  }
  /* Points right when the region is folded, down when open. */
  .region[aria-expanded="false"] .caret {
    rotate: -90deg;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0 0 var(--space-2);
  }
  /* State icons in the map's colors. */
  li {
    --dot: var(--pin-normal);
  }
  li.break {
    --dot: var(--pin-sequence);
  }
  li.out {
    --dot: var(--pin-none);
  }
  /* Checked: gray and struck through, as on the map. */
  li.done {
    --dot: var(--pin-cleared);
  }
  li.done .loc {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  /* Skipped: gray like checked, with the skip mark instead of the check. */
  li.skipped {
    --dot: var(--pin-cleared);
  }
  li.skipped .loc {
    color: var(--text-dim);
  }
  li {
    position: relative;
  }
  /* As tall as the row it sits on (one line plus the row's padding), with
     its icon in the middle. */
  .skip-btn {
    position: absolute;
    top: 0;
    right: var(--space-2);
    z-index: 1;
    box-sizing: border-box;
    height: calc(1lh + 2 * var(--space-1));
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 4px;
    color: var(--text-dim);
    background: var(--bg-hover);
    border-color: transparent;
    opacity: 0;
    transition:
      opacity var(--motion-fast) ease-out,
      color var(--motion-fast) ease-out,
      border-color var(--motion-fast) ease-out;
  }
  li:hover > .skip-btn,
  .skip-btn:focus-visible {
    opacity: 1;
  }
  .skip-btn:hover {
    color: var(--text);
    border-color: var(--border);
  }
  .excl-mark {
    color: var(--excluded);
    margin-right: var(--space-1);
  }
  /* A region's tally: one icon and count per state, in the state's color. */
  .tally {
    margin-left: auto;
    display: flex;
    gap: var(--space-3);
    font-weight: normal;
    letter-spacing: 0;
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .tally > span {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .t-hinted :global(svg) {
    color: var(--hint);
  }
  .t-in :global(svg) {
    color: var(--pin-normal);
  }
  .t-break :global(svg) {
    color: var(--pin-sequence);
  }
  .t-out :global(svg) {
    color: var(--pin-none);
  }
  .t-done,
  .t-skipped {
    color: var(--text-dim);
  }
  .stand {
    color: var(--dot);
    margin-right: var(--space-2);
  }
  /* Hint and excluded notes: boxed like the logic explanation below them,
     edged in their mark's color. */
  .note {
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3);
    margin: var(--space-1) 0 var(--space-2);
    border-left: 2px solid var(--note);
    background: var(--bg-field);
    border-radius: 0 var(--radius) var(--radius) 0;
  }
  .note p {
    margin: var(--space-1) 0 0;
  }
  .note-head {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-weight: 600;
    color: var(--note);
  }

  /* The whole row is the button, panel edge to panel edge. */
  .loc {
    display: flex;
    align-items: center;
    width: 100%;
    /* Static rows are divs: count the padding in the width, as buttons do. */
    box-sizing: border-box;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    border-radius: 0;
    padding: var(--space-1) var(--space-3) var(--space-1) 1.4rem;
    text-align: left;
    cursor: pointer;
  }
  /* Every row lights under the pointer (its skip button is there too);
     fading like the app's other hovers. */
  .loc {
    transition: background-color var(--motion-fast) ease-out;
  }
  .loc:hover,
  li:hover > .loc,
  .loc[aria-expanded="true"] {
    background: var(--bg-hover);
  }
  /* Nothing to open: plain text, not a button. */
  .loc.static {
    cursor: default;
  }
  .summary .none {
    color: var(--pin-none);
  }

  /* All the slot's checks: done, then in the map's colors. */
  /* A thin rounded track under the summary. */
  .bar {
    display: flex;
    height: 4px;
    margin: 0 var(--space-3) var(--space-2);
    border-radius: 2px;
    overflow: hidden;
    background: var(--bg-field);
  }
  .bar span {
    min-width: 1px;
    transition: width 500ms ease-out;
  }
  /* Go mode: a filled pill, the one loud thing in the summary. */
  .go {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2);
    border-radius: var(--radius-pill);
    font-weight: 600;
    color: var(--bg);
  }
  .go-in {
    background: var(--pin-normal);
  }
  .go-break {
    background: var(--pin-sequence);
  }
  .seg-done {
    background: var(--pin-cleared);
  }
  /* Skipped: the checked gray, lighter, next to it. */
  .seg-skipped {
    background: color-mix(in srgb, var(--pin-cleared) 60%, var(--bg-field));
  }
  .seg-in {
    background: var(--pin-normal);
  }
  .seg-break {
    background: var(--pin-sequence);
  }
  .seg-out {
    background: var(--pin-none);
  }
  .seg-other {
    background: var(--bg-hover);
  }
  .diff-toggle {
    font-size: var(--text-sm);
    padding: 0 var(--space-3);
  }
  .diff-toggle.on {
    border-color: #e0a040;
    color: #e0a040;
  }
  /* Under the name, past the dot: the diff line and a row's details. */
  li {
    --indent: calc(1.4rem + 13px + var(--space-2));
  }
  .details {
    padding-left: var(--indent);
    padding-right: var(--space-3);
  }
  .diff {
    display: block;
    margin-left: var(--indent);
    font-size: var(--text-xs);
    color: #e0a040;
  }
  .explain-head {
    margin: var(--space-2) 0 0;
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--text-dim);
  }
  .hint-mark {
    margin-right: var(--space-1);
  }
  .error {
    color: var(--danger);
    margin: 0;
  }
  .pad {
    padding: var(--space-2) var(--space-3);
  }
</style>
