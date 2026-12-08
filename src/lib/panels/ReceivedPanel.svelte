<script lang="ts">
  // Every item the user's slots have received. "Collapse" groups repeats of
  // the same item into one row with a count.
  import { ap } from "../ap/store.svelte";
  import type { PanelDef } from "../panels";
  import { itemClass } from "../ap/types";

  let filter = $state("");
  let collapse = $state(true);
  let slotFilter: number | "all" = $state("all");

  interface Row {
    key: string;
    slot: string;
    item: string;
    flags: number;
    count: number;
    sender: string;
    senderMe: boolean;
    location: string;
    order: number;
  }

  let rows = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const out: Row[] = [];
    const grouped = new Map<string, Row>();
    for (const s of ap.slots) {
      if (slotFilter !== "all" && s.id !== slotFilter) continue;
      for (const r of ap.received[s.id] ?? []) {
        if (needle && ![r.item, r.sender, r.location].some((v) => v.toLowerCase().includes(needle))) continue;
        if (collapse) {
          const key = `${s.id}:${r.item}`;
          const g = grouped.get(key);
          if (g) {
            g.count += 1;
            g.order = Math.max(g.order, r.index);
            continue;
          }
          const row: Row = { key, slot: s.name, item: r.item, flags: r.flags, count: 1, sender: "", senderMe: false, location: "", order: r.index };
          grouped.set(key, row);
          out.push(row);
        } else {
          out.push({ key: `${s.id}:${r.index}`, slot: s.name, item: r.item, flags: r.flags, count: 1, sender: r.sender, senderMe: r.sender_me, location: r.location, order: r.index });
        }
      }
    }
    // Newest first.
    return out.sort((a, b) => b.order - a.order);
  });

  // The dock passes every panel its definition; this one does not need it.
  let { def: _def }: { def: PanelDef } = $props();
</script>

<div class="received">
  <div class="toolbar">
    <input placeholder="Filter" bind:value={filter} aria-label="Filter received items" />
    {#if ap.slots.length > 1}
      <select bind:value={slotFilter} aria-label="Slot">
        <option value="all">All slots</option>
        {#each ap.slots as s (s.id)}<option value={s.id}>{s.name}</option>{/each}
      </select>
    {/if}
    <label><input type="checkbox" bind:checked={collapse} /> Collapse</label>
  </div>
  <div class="scroll">
    <table>
      <thead>
        <tr>
          {#if ap.slots.length > 1}<th>Slot</th>{/if}
          <th>Item</th>
          {#if !collapse}<th>From</th><th>Location</th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each rows as r (r.key)}
          <tr>
            {#if ap.slots.length > 1}<td>{r.slot}</td>{/if}
            <td><span class={itemClass(r.flags)}>{r.item}</span>{#if r.count > 1}<span class="count"> ×{r.count}</span>{/if}</td>
            {#if !collapse}
              <td><span class="player" class:me={r.senderMe}>{r.sender}</span></td>
              <td class="location">{r.location}</td>
            {/if}
          </tr>
        {:else}
          <tr><td colspan="4" class="empty">{ap.slots.length ? "No items received yet." : "Connect a slot to see received items."}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

<style>
  .received {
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
  }
  select {
    font: inherit;
    color: inherit;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: 4px;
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
    padding: 0.3rem 0.5rem;
  }
  td {
    padding: 0.2rem 0.5rem;
    border-bottom: 1px solid var(--border);
  }
  .count {
    color: var(--text-dim);
  }
  .empty {
    text-align: center;
    color: var(--text-dim);
    padding: 2rem;
  }
</style>
