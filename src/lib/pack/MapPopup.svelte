<script lang="ts">
  // An open pin's checks: each section, with its checks under it, their
  // states, and why they are or are not in logic.
  import X from "@lucide/svelte/icons/x";
  import { prefs } from "../prefs.svelte";
  import { skips } from "../skips.svelte";
  import { checkLevel, excludedIds, levelKind, utLevels } from "../checks";
  import { ap } from "../ap/store.svelte";
  import AskHint from "../ap/AskHint.svelte";
  import HintNote from "../ap/HintNote.svelte";
  import { hintOnOwn } from "../ap/types";
  import CheckRow from "../ui/CheckRow.svelte";
  import ExcludedNote from "../ui/ExcludedNote.svelte";
  import StateBar from "../ui/StateBar.svelte";
  import type { StateKind } from "../ui/StateIcon.svelte";
  import StateTally from "../ui/StateTally.svelte";
  import Explain from "../ut/Explain.svelte";
  import { opensMark } from "../ut/opens.svelte";
  import { ut } from "../ut/store.svelte";
  import PackExplain from "./PackExplain.svelte";
  import { hintMark } from "./pins";
  import { popupFilter } from "./popupFilter.svelte";
  import { pack } from "./store.svelte";
  import { Level, type Pin } from "./types";

  let { pin, onclose }: { pin: Pin; onclose: () => void } = $props();

  // Each check's own level under the pack's rules.
  $effect(() => pack.useRated());
  const packRated = $derived(new Map((pack.rated?.locations ?? []).map((l) => [l.id, l])));

  /** The tracked slot, while it is connected. */
  const hintSlot = $derived.by(() => {
    const id = pack.sectionLocs?.slot;
    return id == null ? null : (ap.connected.find((s) => s.id === id) ?? null);
  });
  const logic = $derived(hintSlot ? (ut.slots[String(hintSlot.id)] ?? null) : null);
  /** Universal Tracker's levels, while it colors the map. */
  const utRated = $derived(utLevels(pack.logic?.active === "ut" && logic?.ok ? logic : null));
  const excluded = $derived(excludedIds(logic));

  const locsOf = (section: number) => pack.sectionLocs?.sections[String(section)] ?? [];
  const unchecked = (section: number) => locsOf(section).filter((l) => !l.checked);
  /** Whether all a section has left (or had, when it is done) is excluded. */
  function sectionExcluded(section: number): boolean {
    const left = unchecked(section);
    const locs = left.length ? left : locsOf(section);
    return locs.length > 0 && locs.every((l) => excluded.has(l.id));
  }
  const sectionLevel = (own: number) => pack.levels.sections[own] ?? Level.Normal;
  /** A check's own level: a group's section is reachable as soon as one of
   *  its checks is. The section's when nothing rates the check. */
  const levelOf = (id: number, own: number) => checkLevel(utRated.get(id), packRated.get(id)?.level) ?? sectionLevel(own);
  /** A section's unchecked checks, each with its own state. */
  const checksOf = (target: number, own: number) =>
    unchecked(target).map((l) => ({ l, kind: skips.has(hintSlot?.id ?? null, l.id) ? ("skipped" as const) : levelKind(levelOf(l.id, own)) }));

  /** The check whose details are open. */
  let openLoc: number | null = $state(null);
  /** The hint on one of the tracked slot's checks. */
  const hintOf = (id: number) => (hintSlot ? hintOnOwn(ap.hints[hintSlot.id], hintSlot, id) : undefined);
  /** Whether a check's details would show anything: its hint, that it is
   *  excluded, why it is not in logic, or the button to ask for a hint.
   *  Checks with nothing to show are not clickable. */
  function hasDetails(id: number, own: number): boolean {
    return !!hintOf(id) || excluded.has(id) || levelOf(id, own) !== Level.Normal || (!!hintSlot && prefs.askHints);
  }

  /** The pin's sections that the popup filter lets through. */
  const shown = $derived(
    pack.pinSections(pin).filter(({ own, target }) => {
      if (pack.sectionSkipped(target)) return popupFilter.lists("skipped");
      if (pack.sectionDone(target)) return popupFilter.lists("done");
      const checks = checksOf(target, own);
      if (checks.length) return checks.some((c) => popupFilter.lists(c.kind));
      return popupFilter.lists(levelKind(sectionLevel(own)));
    }),
  );

  /** Checks by state: a pin's listed sections for the title's counts, or all
   *  of its sections for the progress bar. */
  function checksByState(sections: { own: number; target: number }[], withChecked = false): { k: StateKind; n: number }[] {
    const n: Partial<Record<StateKind, number>> = {};
    const add = (k: StateKind, by: number) => (n[k] = (n[k] ?? 0) + by);
    for (const { own, target } of sections) {
      const total = Math.max(1, pack.sectionTotal(target));
      if (pack.sectionDone(target)) {
        add("done", total);
        continue;
      }
      const skipped = pack.sectionSkips(target);
      const left = Math.max(1, pack.sectionLeft(target));
      // A listed section shows its checked part as "2/3 left" instead.
      if (withChecked) add("done", Math.max(0, total - left));
      const checks = checksOf(target, own);
      if (checks.length) {
        for (const c of checks) if (withChecked || popupFilter.lists(c.kind)) add(c.kind, 1);
        continue;
      }
      add("skipped", skipped);
      add(levelKind(sectionLevel(own)), Math.max(0, left - skipped));
    }
    return (["in", "break", "inspect", "out", "skipped", "done"] as const).map((k) => ({ k, n: n[k] ?? 0 })).filter((t) => t.n);
  }
</script>

{#snippet details(l: { id: number; name: string }, s: number, own: number)}
  {@const h = hintOf(l.id)}
  <div class="details">
    {#if h}<HintNote hint={h} />{/if}
    {#if excluded.has(l.id)}<ExcludedNote />{/if}
    <!-- Explain with whatever colors the pins: UT, or the pack's rules.
         Only what is not in logic needs explaining. -->
    {#if levelOf(l.id, own) !== Level.Normal}
      {#if pack.logic?.active === "ut" && hintSlot && logic?.ok}
        <Explain slot={hintSlot.id} location={l.id} />
      {:else}
        <PackExplain section={packRated.get(l.id)?.section ?? s} />
      {/if}
    {/if}
    {#if hintSlot && !h}
      <!-- Last, after everything known about the check; asks first. -->
      <AskHint slot={hintSlot} location={l.name} />
    {/if}
  </div>
{/snippet}

{#snippet checkRow(l: { id: number; name: string }, s: number, own: number, kind: StateKind, name: string, hint: { color: string; label: string } | null, note: string, sub: boolean)}
  <CheckRow
    {kind}
    {name}
    {hint}
    itemFlags={hintOf(l.id)?.item_flags}
    opens={opensMark(hintOf(l.id))}
    excluded={excluded.has(l.id)}
    {note}
    {sub}
    open={openLoc === l.id}
    ontoggle={hasDetails(l.id, own) ? () => (openLoc = openLoc === l.id ? null : l.id) : undefined}
    skipped={skips.has(hintSlot?.id ?? null, l.id)}
    onskip={hintSlot ? () => skips.set(hintSlot.id, l.id, !skips.has(hintSlot.id, l.id)) : undefined}
  >
    {#if openLoc === l.id}{@render details(l, s, own)}{/if}
  </CheckRow>
{/snippet}

{#if pack.view}
  {@const loc = pack.view.locations[pin.location]}
  <div class="popup-head">
    <div class="title">
      <span class="area">{loc.name}</span>
      <StateTally tally={checksByState(shown)} />
      <button class="x" onclick={onclose} aria-label="Close"><X size={14} /></button>
    </div>
    <!-- Every check here, whatever the filter hides. -->
    <StateBar parts={checksByState(pack.pinSections(pin), true)} />
  </div>
  {#each shown as { own, target: s } (own)}
    {@const def = pack.view.sections[s]}
    {@const total = pack.sectionTotal(s)}
    {@const shownName = pack.view.sections[own].name || def.name || loc.name}
    {@const done = pack.sectionDone(s)}
    {@const skipped = pack.sectionSkipped(s)}
    {@const kind = skipped ? "skipped" : levelKind(done ? Level.Cleared : sectionLevel(own))}
    {@const checks = hintSlot && !done ? checksOf(s, own) : []}
    {@const one = checks.length === 1 ? checks[0] : null}
    {@const hl = skipped ? null : hintMark(pack.sectionHighlight(s))}
    {@const leftText = total > 1 && !done && !skipped ? `${pack.sectionLeft(s) - pack.sectionSkips(s)}/${total} left` : ""}
    {#if one}
      {@render checkRow(one.l, s, own, one.kind, shownName, hl, leftText, false)}
    {:else}
      <CheckRow {kind} name={shownName} hint={hl} excluded={sectionExcluded(s)} note={leftText} />
      {#each checks.filter((c) => popupFilter.lists(c.kind)) as c (c.l.id)}
        {@const l = c.l}
        {@render checkRow(l, s, own, c.kind, l.name, c.kind === "skipped" ? null : hintMark(pack.hintedLocs.get(l.id)), "", true)}
      {/each}
    {/if}
  {/each}
  {#if shown.length === 0}
    <p class="filtered">Every check here is hidden by the map's filter.</p>
  {/if}
{/if}

<style>
  .filtered {
    margin: var(--space-1) var(--space-3) 0;
    color: var(--text-dim);
  }
  /* The title and progress bar stay while the rows scroll under them. */
  .popup-head {
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--bg-panel);
  }
  /* As In Logic's area headers, in small capitals.
     The close button fits its icon, so it doesn't stretch the row. */
  .title {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-3) var(--space-1);
  }
  .area {
    min-width: 0;
    font-size: var(--text-xs);
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }
  .x {
    flex: none;
    display: flex;
    padding: 2px;
    background: none;
    border: none;
    color: var(--text-dim);
    cursor: pointer;
  }
  .x:hover {
    color: var(--text);
  }
  /* Under the name (CheckRow's --indent), as in the In Logic list. */
  .details {
    padding: 0 var(--space-3) 0 var(--indent);
  }
</style>
