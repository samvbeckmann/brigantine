<script lang="ts">
  // Hints for all connected slots in one sortable table, plus every other
  // player's when the room's web tracker is set. The receiving slot can set
  // a hint's status (priority, avoid, …) from the status column. Columns can
  // be resized, hidden and reordered. The relay's web page shows the room's
  // hints from the relay, as a list where a table would not fit.
  // Opens says how many checks an item would put in logic for its receiver.
  // A mark before each location says whether its finder can get it now, from
  // this app's logic for that slot or else the relay's.
  import { onDestroy, untrack } from "svelte";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import Select from "../ui/Select.svelte";
  import OptionsMenu from "../ui/OptionsMenu.svelte";
  import ColumnOptions from "../ui/ColumnOptions.svelte";
  import { ColumnLayout } from "../ui/columns.svelte";
  import { ap } from "../ap/store.svelte";
  import type { PanelDef } from "../panels";
  import { apClient } from "../ap/client";
  import { webTracker } from "../overview/store.svelte";
  import { relay, relaySlotId } from "../relay/store.svelte";
  import { ut } from "../ut/store.svelte";
  import { opens, opensLabel } from "../ut/opens.svelte";
  import StateIcon, { STATE_LABEL } from "../ui/StateIcon.svelte";
  import { HINT_STATUS, HINT_STATUS_LABEL, ITEM_FLAGS, itemClass, type HintView, type SlotId } from "../ap/types";

  type Col = "item" | "opens" | "receiving" | "location" | "finding" | "entrance" | "status";
  const layout = new ColumnLayout<Col>("hints", [
    { key: "item", label: "Item", width: 190 },
    { key: "opens", label: "Opens", width: 70 },
    { key: "receiving", label: "Receiving", width: 110 },
    { key: "location", label: "Location", width: 230 },
    { key: "finding", label: "Finding", width: 110 },
    { key: "entrance", label: "Entrance", width: 120 },
    { key: "status", label: "Status", width: 120, min: 90 },
  ]);
  // The web page has only the relay's counts, and an older one has none.
  const shown = (k: Col) => k !== "opens" || !relay.alone || relay.hasOpens;
  const cols = $derived(layout.visible(shown));

  // Unfound, wanted hints first when sorting by status.
  const STATUS_ORDER: Record<number, number> = { 30: 0, 0: 1, 10: 2, 20: 3, 40: 4 };
  const SETTABLE = [HINT_STATUS.priority, HINT_STATUS.unspecified, HINT_STATUS.no_priority, HINT_STATUS.avoid];
  /** Items sort by importance: progression (and useful too), progression,
   *  useful, filler, then traps. */
  function importance(flags: number): number {
    if (flags & ITEM_FLAGS.trap) return 4;
    const prog = flags & ITEM_FLAGS.progression;
    const useful = flags & ITEM_FLAGS.useful;
    return prog && useful ? 0 : prog ? 1 : useful ? 2 : 3;
  }

  let filter = $state("");
  let hideFound = $state(localStorage.getItem("brigantine.hints.hideFound") !== "false");
  let onlyIn = $state(localStorage.getItem("brigantine.hints.onlyIn") === "true");
  // On the web page only your own hints, until you ask for the rest.
  let everyone = $state((localStorage.getItem("brigantine.hints.everyone") ?? String(!relay.alone)) !== "false");
  let width = $state(0);
  const narrow = $derived(relay.alone && width < 640);
  $effect(() => localStorage.setItem("brigantine.hints.everyone", String(everyone)));
  $effect(() => localStorage.setItem("brigantine.hints.hideFound", String(hideFound)));
  $effect(() => localStorage.setItem("brigantine.hints.onlyIn", String(onlyIn)));

  const key = (h: HintView) => `${h.finding_player}:${h.location_id}`;
  // Our own connections' hints, then the web tracker's for everyone else.
  const all = $derived.by(() => {
    if (relay.alone) return relay.hints.filter((h) => everyone || h.receiving_me || h.finding_me).map((hint) => ({ hint, slot: -1 as SlotId }));
    const own = ap.allHints;
    const web = webTracker.data?.hints ?? [];
    if (!everyone || !web.length) return own;
    const have = new Set(own.map(({ hint }) => key(hint)));
    return [...own, ...web.filter((h) => !have.has(key(h))).map((hint) => ({ hint, slot: -1 as SlotId }))];
  });

  type Level = "in" | "break" | "out";
  /** The finder of a hint, by relaySlotId. Only the relay's hints name
   *  their team; the others are from a connected slot's own. */
  function finder(h: HintView, slot: SlotId): SlotId {
    const team = (h as { team?: number }).team ?? ap.slots.find((s) => s.id === slot)?.team ?? ap.connected.find((s) => s.team !== null)?.team ?? 0;
    return relaySlotId({ team, slot: h.finding_player });
  }
  const finders = $derived([...new Set(all.filter(({ hint }) => !hint.found).map(({ hint, slot }) => finder(hint, slot)))].sort((a, b) => b - a));
  /** This app's own logic, by relaySlotId, for the slots it has. */
  const local = $derived(
    new Map(ap.connected.flatMap((s) => (s.team !== null && s.slot !== null && ut.slots[String(s.id)]?.ok ? [[relaySlotId({ team: s.team, slot: s.slot }), ut.slots[String(s.id)]] as const] : []))),
  );
  // The relay is asked for the rest.
  const askIds = $derived(relay.hasLists ? finders.filter((id) => !local.has(id)) : []);
  $effect(() => {
    const ids = askIds;
    untrack(() => relay.show("hints", ids));
  });
  onDestroy(() => relay.show("hints", null));
  const levels = $derived(
    new Map(
      finders.map((id) => {
        const logic = local.get(id) ?? relay.lists[id];
        const at = new Map<number, Level>();
        if (logic?.ok) {
          for (const l of logic.locations) at.set(l.id, l.glitched ? "break" : "in");
          for (const l of logic.out_of_logic) at.set(l.id, "out");
        }
        return [id, at] as const;
      }),
    ),
  );
  /** Whether the finder can get a hinted item now; undefined when it is
   *  found already, or nothing here knows that slot's logic. */
  const levelOf = (h: HintView, slot: SlotId): Level | undefined => (h.found ? undefined : levels.get(finder(h, slot))?.get(h.location_id));
  const LEVEL_ORDER = { in: 0, break: 1, out: 2 };

  let sortBy: Col = $state("status");
  let asc = $state(true);
  let error: string | null = $state(null);

  let rows = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const list = all.map((r) => ({ ...r, level: levelOf(r.hint, r.slot), opens: opens.of(r.hint) })).filter(
      ({ hint: h, level }) =>
        (!hideFound || !h.found) &&
        (!onlyIn || level === "in") &&
        (!needle || [h.item, h.receiving, h.location, h.finding, h.entrance].some((v) => v.toLowerCase().includes(needle))),
    );
    const sortKey = (h: HintView) =>
      sortBy === "status"
        ? String(STATUS_ORDER[h.status] ?? 9)
        : sortBy === "item"
          ? `${importance(h.item_flags)}${h.item.toLowerCase()}`
          : sortBy === "opens"
            ? String(opens.of(h)).padStart(5, "0")
            : String(h[sortBy]).toLowerCase();
    const reach = (l?: Level) => (l ? LEVEL_ORDER[l] : 3);
    list.sort((a, b) => sortKey(a.hint).localeCompare(sortKey(b.hint)) * (asc ? 1 : -1) || reach(a.level) - reach(b.level) || a.hint.item.localeCompare(b.hint.item));
    return list;
  });
  const doable = $derived(rows.filter((r) => r.level === "in").length);

  function sort(col: Col) {
    if (sortBy === col) asc = !asc;
    else {
      sortBy = col;
      // The most first.
      asc = col !== "opens";
    }
  }

  async function setStatus(slot: SlotId, h: HintView, status: number) {
    try {
      error = null;
      await apClient.updateHint(slot, h.finding_player, h.location_id, status);
    } catch (e) {
      error = String(e);
    }
  }

  // The dock passes every panel its definition; this one does not need it.
  let { def: _def }: { def: PanelDef } = $props();
</script>

{#snippet mark(h: HintView, level: Level | undefined)}
  {#if level}<span class="mark {level}" role="img" aria-label={STATE_LABEL[level]} title="{STATE_LABEL[level]} for {h.finding}"><StateIcon kind={level} /></span>{/if}
{/snippet}

{#snippet more(h: HintView, n: number)}
  {#if n}<span class="opens" title={opensLabel(n, h.receiving)}>+{n}</span>{/if}
{/snippet}

{#snippet cell(c: Col, h: HintView, slot: SlotId, level: Level | undefined, n: number)}
  {#if c === "item"}
    <td class={itemClass(h.item_flags)}>{h.item}</td>
  {:else if c === "opens"}
    <td>{@render more(h, n)}</td>
  {:else if c === "receiving"}
    <td><span class="player" class:me={h.receiving_me}>{h.receiving}</span></td>
  {:else if c === "location"}
    <td class="location">{@render mark(h, level)}{h.location}</td>
  {:else if c === "finding"}
    <td><span class="player" class:me={h.finding_me}>{h.finding}</span></td>
  {:else if c === "entrance"}
    <td class="entrance">{h.entrance}</td>
  {:else}
    <td class="status-cell">
      {#if h.can_update}
        <Select
          compact
          label="Hint status for {h.item}"
          value={h.status}
          options={SETTABLE.map((s) => ({ value: s, label: HINT_STATUS_LABEL[s], cls: `status s${s}` }))}
          onchange={(v) => setStatus(slot, h, v)}
        />
      {:else}
        <span class="status s{h.status}">{HINT_STATUS_LABEL[h.status] ?? h.status}</span>
      {/if}
    </td>
  {/if}
{/snippet}

<div class="hints" bind:clientWidth={width}>
  <div class="toolbar">
    <input placeholder="Filter" bind:value={filter} aria-label="Filter hints" />
    <span class="count">{rows.length} hint{rows.length === 1 ? "" : "s"}{#if doable && !onlyIn}, <span class="doable" title="Hinted items their finder can get now">{doable} in logic</span>{/if}</span>
    <OptionsMenu label="Hint options and columns">
      <label class="toggle"><input type="checkbox" bind:checked={hideFound} /> Hide found</label>
      <label class="toggle" title="Only hints whose finder can get the item now"><input type="checkbox" bind:checked={onlyIn} /> Only in logic</label>
      {#if webTracker.data || relay.alone}
        <label class="toggle" title={relay.alone ? "Include hints that don't involve you" : "Include every player's hints from the room's web tracker"}>
          <input type="checkbox" bind:checked={everyone} /> All players
        </label>
      {/if}
      {#if !narrow}<ColumnOptions {layout} />{/if}
    </OptionsMenu>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  {#if narrow}
    <ul class="scroll rows">
      {#each rows as { hint: h, level, opens: n } (key(h))}
        <li class:found={h.found}>
          <div class="top"><span><span class="player" class:me={h.receiving_me}>{h.receiving}'s</span> <span class={itemClass(h.item_flags)}>{h.item}</span> {@render more(h, n)}</span>{#if h.status !== HINT_STATUS.unspecified}<span class="status s{h.status}">{HINT_STATUS_LABEL[h.status] ?? h.status}</span>{/if}</div>
          <div class="sub">
            <span class="player" class:me={h.finding_me}>{h.finding}'s</span> {@render mark(h, level)}{h.location}{h.entrance ? ` (${h.entrance})` : ""}
          </div>
        </li>
      {:else}
        <li class="empty">No hints.</li>
      {/each}
    </ul>
  {:else}
  <div class="scroll">
    <table class="cols" style:min-width="{layout.total(shown)}px">
      <colgroup>
        {#each cols as c (c.key)}<col style:width="{layout.width(c.key)}px" />{/each}
        <col />
      </colgroup>
      <thead>
        <tr>
          {#each cols as c (c.key)}
            <th aria-sort={sortBy === c.key ? (asc ? "ascending" : "descending") : "none"}>
              <button
                class="sort"
                onclick={() => sort(c.key)}
                title={c.key === "item" ? "Sort by importance (progression, useful, filler, trap), then name" : c.key === "opens" ? "Checks the item would put in logic. Sort by how many" : `Sort by ${c.label.toLowerCase()}`}
                ><span class="th-label">{c.label}{#if sortBy === c.key}{#if asc}<ArrowUp size={12} />{:else}<ArrowDown size={12} />{/if}{/if}</span></button
              >
              <span
                class="col-resize"
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize {c.label}"
                title="Drag to resize; double-click to reset"
                onpointerdown={(e) => layout.startResize(e, c.key)}
                ondblclick={() => layout.resetWidth(c.key)}
              ></span>
            </th>
          {/each}
          <th aria-hidden="true"></th>
        </tr>
      </thead>
      <tbody>
        {#each rows as { hint: h, slot, level, opens: n } (key(h))}
          <tr class:found={h.found}>
            {#each cols as c (c.key)}{@render cell(c.key, h, slot, level, n)}{/each}
            <td></td>
          </tr>
        {:else}
          <tr><td colspan={cols.length + 1} class="empty">{ap.slots.length || relay.alone ? "No hints." : "Connect a slot to see hints."}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  {/if}
</div>

<style>
  .hints {
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: var(--text-md);
  }
  .count {
    color: var(--text-dim);
    white-space: nowrap;
  }
  .doable,
  .opens,
  .mark.in {
    color: var(--pin-normal);
  }
  .mark.break {
    color: var(--pin-sequence);
  }
  .mark.out {
    color: var(--pin-none);
  }
  .mark {
    display: inline-block;
    margin-right: var(--space-2);
    /* The 13px icon's middle at the middle of the capitals (0.7em tall). */
    vertical-align: calc(0.35em - 6.5px);
  }
  .mark :global(svg) {
    display: block;
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .sort {
    width: 100%;
    text-align: left;
    border: none;
    border-radius: 0;
    background: none;
    padding: 0;
  }
  td {
    vertical-align: top;
  }
  .status-cell {
    overflow: visible;
  }
  .top {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
  }
  li.found,
  tr.found td {
    opacity: 0.55;
  }
  .error {
    margin: var(--space-2) var(--space-3);
    color: var(--danger);
  }
</style>
