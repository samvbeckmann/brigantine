<script lang="ts">
  // Hints for all connected slots in one sortable table, plus every other
  // player's when the room's web tracker is set. The receiving slot can set
  // a hint's status (priority, avoid, …) from the status column.
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import Select from "../ui/Select.svelte";
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import { ap } from "../ap/store.svelte";
  import type { PanelDef } from "../panels";
  import { apClient } from "../ap/client";
  import { webTracker } from "../overview/store.svelte";
  import { HINT_STATUS, HINT_STATUS_LABEL, itemClass, type HintView, type SlotId } from "../ap/types";

  type Col = "item" | "receiving" | "location" | "finding" | "entrance" | "status";
  const COLS: { key: Col; label: string }[] = [
    { key: "item", label: "Item" },
    { key: "receiving", label: "Receiving" },
    { key: "location", label: "Location" },
    { key: "finding", label: "Finding" },
    { key: "entrance", label: "Entrance" },
    { key: "status", label: "Status" },
  ];
  // Unfound, wanted hints first when sorting by status.
  const STATUS_ORDER: Record<number, number> = { 30: 0, 0: 1, 10: 2, 20: 3, 40: 4 };
  const SETTABLE = [HINT_STATUS.priority, HINT_STATUS.unspecified, HINT_STATUS.no_priority, HINT_STATUS.avoid];

  let filter = $state("");
  let hideFound = $state(true);
  let everyone = $state(localStorage.getItem("brigantine.hints.everyone") !== "false");
  $effect(() => localStorage.setItem("brigantine.hints.everyone", String(everyone)));

  const key = (h: HintView) => `${h.finding_player}:${h.location_id}`;
  // Our own connections' hints, then the web tracker's for everyone else.
  const all = $derived.by(() => {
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
      sortBy === "status" ? String(STATUS_ORDER[h.status] ?? 9) : String(h[sortBy]).toLowerCase();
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

<div class="hints">
  <div class="toolbar">
    <input placeholder="Filter" bind:value={filter} aria-label="Filter hints" />
    <label><input type="checkbox" bind:checked={hideFound} /> Hide found</label>
    {#if webTracker.data}
      <label title="Include every player's hints from the room's web tracker">
        <input type="checkbox" bind:checked={everyone} /> All players
      </label>
    {/if}
    <span class="count">{rows.length} hint{rows.length === 1 ? "" : "s"}</span>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  <div class="scroll">
    <table>
      <thead>
        <tr>
          {#each COLS as c (c.key)}
            <th aria-sort={sortBy === c.key ? (asc ? "ascending" : "descending") : "none"}>
              <button onclick={() => sort(c.key)}>{c.label}{#if sortBy === c.key}{#if asc}<ArrowUp size={12} />{:else}<ArrowDown size={12} />{/if}{/if}</button>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each rows as { hint: h, slot } (key(h))}
          <tr class:found={h.found}>
            <td class={itemClass(h.item_flags)}>{h.item}</td>
            <td><span class="player" class:me={h.receiving_me}>{h.receiving}</span></td>
            <td class="location">{h.location}</td>
            <td><span class="player" class:me={h.finding_me}>{h.finding}</span></td>
            <td class="entrance">{h.entrance}</td>
            <td>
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
          </tr>
        {:else}
          <tr><td colspan="6" class="empty">{ap.slots.length ? "No hints." : "Connect a slot to see hints."}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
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
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--bg-bar);
    text-align: left;
    padding: 0;
  }
  th button {
    width: 100%;
    text-align: left;
    border: none;
    border-radius: 0;
    background: none;
    font-weight: 600;
    padding: var(--space-2) var(--space-3);
  }
  td {
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--border);
    vertical-align: top;
  }
  tr.found td {
    opacity: 0.55;
  }
  .error {
    margin: var(--space-2) var(--space-3);
    color: var(--danger);
  }
</style>
