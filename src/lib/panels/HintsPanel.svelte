<script lang="ts">
  // Hints for all connected slots in one sortable table. The receiving slot
  // can set a hint's status (priority, avoid, …) from the status column.
  import { ap } from "../ap/store.svelte";
  import type { PanelDef } from "../panels";
  import { apClient } from "../ap/client";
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
  let sortBy: Col = $state("status");
  let asc = $state(true);
  let error: string | null = $state(null);

  let rows = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const list = ap.allHints.filter(
      ({ hint: h }) =>
        (!hideFound || !h.found) &&
        (!needle || [h.item, h.receiving, h.location, h.finding, h.entrance].some((v) => v.toLowerCase().includes(needle))),
    );
    const key = (h: HintView) =>
      sortBy === "status" ? String(STATUS_ORDER[h.status] ?? 9) : String(h[sortBy]).toLowerCase();
    list.sort((a, b) => key(a.hint).localeCompare(key(b.hint)) * (asc ? 1 : -1) || a.hint.item.localeCompare(b.hint.item));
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
    <span class="count">{rows.length} hint{rows.length === 1 ? "" : "s"}</span>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  <div class="scroll">
    <table>
      <thead>
        <tr>
          {#each COLS as c (c.key)}
            <th aria-sort={sortBy === c.key ? (asc ? "ascending" : "descending") : "none"}>
              <button onclick={() => sort(c.key)}>{c.label}{sortBy === c.key ? (asc ? " ▲" : " ▼") : ""}</button>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each rows as { hint: h, slot } (`${h.finding_player}:${h.location_id}`)}
          <tr class:found={h.found}>
            <td class={itemClass(h.item_flags)}>{h.item}</td>
            <td><span class="player" class:me={h.receiving_me}>{h.receiving}</span></td>
            <td class="location">{h.location}</td>
            <td><span class="player" class:me={h.finding_me}>{h.finding}</span></td>
            <td class="entrance">{h.entrance}</td>
            <td>
              {#if h.can_update}
                <select
                  class="status s{h.status}"
                  value={h.status}
                  onchange={(e) => setStatus(slot, h, Number((e.target as HTMLSelectElement).value))}
                  aria-label="Hint status for {h.item}"
                >
                  {#each SETTABLE as s (s)}<option value={s}>{HINT_STATUS_LABEL[s]}</option>{/each}
                </select>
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
    font-size: 0.85rem;
  }
  .toolbar {
    display: flex;
    gap: 0.6rem;
    align-items: center;
    padding: 0.3rem 0.4rem;
    border-bottom: 1px solid var(--border);
  }
  .toolbar input[placeholder] {
    flex: 1;
    min-width: 0;
  }
  .toolbar label {
    display: flex;
    gap: 0.3rem;
    align-items: center;
    color: var(--text-dim);
    white-space: nowrap;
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
    padding: 0.3rem 0.5rem;
  }
  td {
    padding: 0.2rem 0.5rem;
    border-bottom: 1px solid var(--border);
    vertical-align: top;
  }
  tr.found td {
    opacity: 0.55;
  }
  select.status {
    font: inherit;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 0 0.2rem;
  }
  .empty {
    text-align: center;
    color: var(--text-dim);
    padding: 2rem;
  }
  .error {
    margin: 0.3rem 0.5rem;
    color: var(--danger);
  }
</style>
