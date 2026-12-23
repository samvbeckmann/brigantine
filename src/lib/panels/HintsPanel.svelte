<script lang="ts">
  // Hints for all connected slots in one sortable table, plus every other
  // player's when the room's web tracker is set. The receiving slot can set
  // a hint's status (priority, avoid, …) from the status column. Columns can
  // be resized, hidden and reordered. The relay's web page shows the room's
  // hints from the relay, as a list where a table would not fit.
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
  import { relay } from "../relay/store.svelte";
  import { HINT_STATUS, HINT_STATUS_LABEL, ITEM_FLAGS, itemClass, type HintView, type SlotId } from "../ap/types";

  type Col = "item" | "receiving" | "location" | "finding" | "entrance" | "status";
  const layout = new ColumnLayout<Col>("hints", [
    { key: "item", label: "Item", width: 190 },
    { key: "receiving", label: "Receiving", width: 110 },
    { key: "location", label: "Location", width: 230 },
    { key: "finding", label: "Finding", width: 110 },
    { key: "entrance", label: "Entrance", width: 120 },
    { key: "status", label: "Status", width: 120, min: 90 },
  ]);
  const cols = $derived(layout.visible());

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
  // On the web page only your own hints, until you ask for the rest.
  let everyone = $state((localStorage.getItem("brigantine.hints.everyone") ?? String(!relay.alone)) !== "false");
  let width = $state(0);
  const narrow = $derived(relay.alone && width < 640);
  $effect(() => localStorage.setItem("brigantine.hints.everyone", String(everyone)));
  $effect(() => localStorage.setItem("brigantine.hints.hideFound", String(hideFound)));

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
  let sortBy: Col = $state("status");
  let asc = $state(true);
  let error: string | null = $state(null);

  let rows = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const list = all.filter(
      ({ hint: h }) =>
        (!hideFound || !h.found) &&
        (!needle || [h.item, h.receiving, h.location, h.finding, h.entrance].some((v) => v.toLowerCase().includes(needle))),
    );
    const sortKey = (h: HintView) =>
      sortBy === "status"
        ? String(STATUS_ORDER[h.status] ?? 9)
        : sortBy === "item"
          ? `${importance(h.item_flags)}${h.item.toLowerCase()}`
          : String(h[sortBy]).toLowerCase();
    list.sort((a, b) => sortKey(a.hint).localeCompare(sortKey(b.hint)) * (asc ? 1 : -1) || a.hint.item.localeCompare(b.hint.item));
    return list;
  });

  function sort(col: Col) {
    if (sortBy === col) asc = !asc;
    else {
      sortBy = col;
      asc = true;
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

{#snippet cell(c: Col, h: HintView, slot: SlotId)}
  {#if c === "item"}
    <td class={itemClass(h.item_flags)}>{h.item}</td>
  {:else if c === "receiving"}
    <td><span class="player" class:me={h.receiving_me}>{h.receiving}</span></td>
  {:else if c === "location"}
    <td class="location">{h.location}</td>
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
    <span class="count">{rows.length} hint{rows.length === 1 ? "" : "s"}</span>
    <OptionsMenu label="Hint options and columns">
      <label class="toggle"><input type="checkbox" bind:checked={hideFound} /> Hide found</label>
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
      {#each rows as { hint: h } (key(h))}
        <li class:found={h.found}>
          <div class="top"><span><span class="player" class:me={h.receiving_me}>{h.receiving}'s</span> <span class={itemClass(h.item_flags)}>{h.item}</span></span>{#if h.status !== HINT_STATUS.unspecified}<span class="status s{h.status}">{HINT_STATUS_LABEL[h.status] ?? h.status}</span>{/if}</div>
          <div class="sub">
            <span class="player" class:me={h.finding_me}>{h.finding}'s</span> {h.location}{h.entrance ? ` (${h.entrance})` : ""}
          </div>
        </li>
      {:else}
        <li class="empty">No hints.</li>
      {/each}
    </ul>
  {:else}
  <div class="scroll">
    <table class="cols" style:min-width="{layout.total()}px">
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
                title={c.key === "item" ? "Sort by importance (progression, useful, filler, trap), then name" : `Sort by ${c.label.toLowerCase()}`}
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
        {#each rows as { hint: h, slot } (key(h))}
          <tr class:found={h.found}>
            {#each cols as c (c.key)}{@render cell(c.key, h, slot)}{/each}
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
