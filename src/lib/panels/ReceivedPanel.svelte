<script lang="ts">
  // Every item the user's slots have received. "Collapse" groups repeats of
  // the same item into one row with a count. On the relay's web page the
  // slots are the room's players, and a narrow panel lists items instead.
  import { ap } from "../ap/store.svelte";
  import Select from "../ui/Select.svelte";
  import type { PanelDef } from "../panels";
  import { relay, relaySlotId } from "../relay/store.svelte";
  import { itemClass, type SlotId } from "../ap/types";
  import { ColumnLayout } from "../ui/columns.svelte";

  type Col = "slot" | "item" | "from" | "location";
  const layout = new ColumnLayout<Col>("received", [
    { key: "slot", label: "Slot", width: 100 },
    { key: "item", label: "Item", width: 220 },
    { key: "from", label: "From", width: 120 },
    { key: "location", label: "Location", width: 240 },
  ]);
  // The slot column only with several slots; who sent it and from where
  // only when repeats aren't collapsed into one row.
  const available = (k: Col) => (k === "slot" ? slots.length > 1 && !(relay.alone && slotFilter !== "all") : k === "from" || k === "location" ? !collapse : true);
  const cols = $derived(layout.visible(available));

  let filter = $state("");
  let collapse = $state(true);
  const slots = $derived(relay.alone ? relay.players.map((p) => ({ id: relaySlotId(p), name: p.name, me: p === relay.me })) : ap.slots);
  const received = $derived(relay.alone ? relay.received : ap.received);
  // The id alone: `relay.me` is new with every check, which would undo a pick.
  const mine = $derived(relay.me ? relaySlotId(relay.me) : null);
  /** Starts at whoever is looking on the web page, and follows them. */
  let slotFilter: SlotId | "all" = $derived(mine ?? "all");
  let width = $state(0);
  const narrow = $derived(relay.alone && width < 560);

  interface Row {
    key: string;
    slot: string;
    slotMe: boolean;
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
    for (const s of slots) {
      if (slotFilter !== "all" && s.id !== slotFilter) continue;
      for (const r of received[s.id] ?? []) {
        if (needle && ![r.item, r.sender, r.location].some((v) => v.toLowerCase().includes(needle))) continue;
        if (collapse) {
          const key = `${s.id}:${r.item}`;
          const g = grouped.get(key);
          if (g) {
            g.count += 1;
            g.order = Math.max(g.order, r.index);
            continue;
          }
          const row: Row = { key, slot: s.name, slotMe: s.me, item: r.item, flags: r.flags, count: 1, sender: "", senderMe: false, location: "", order: r.index };
          grouped.set(key, row);
          out.push(row);
        } else {
          out.push({ key: `${s.id}:${r.index}`, slot: s.name, slotMe: s.me, item: r.item, flags: r.flags, count: 1, sender: r.sender, senderMe: r.sender_me, location: r.location, order: r.index });
        }
      }
    }
    // Newest first.
    return out.sort((a, b) => b.order - a.order);
  });

  // The dock passes every panel its definition; this one does not need it.
  let { def: _def }: { def: PanelDef } = $props();
</script>

<div class="received" bind:clientWidth={width}>
  <div class="toolbar">
    <input placeholder="Filter" bind:value={filter} aria-label="Filter received items" />
    {#if slots.length > 1}
      <Select
        label="Slot"
        value={slotFilter}
        options={[{ value: "all" as typeof slotFilter, label: "All slots" }, ...slots.map((s) => ({ value: s.id as typeof slotFilter, label: s.name }))]}
        onchange={(v) => (slotFilter = v)}
      />
    {/if}
    <label><input type="checkbox" bind:checked={collapse} /> Collapse</label>
  </div>
  {#if narrow}
    <ul class="scroll rows">
      {#each rows as r (r.key)}
        <li>
          <div><span class={itemClass(r.flags)}>{r.item}</span>{#if r.count > 1}<span class="count"> ×{r.count}</span>{/if}</div>
          {#if slotFilter === "all" || !collapse}
            <div class="sub">
              {#if slotFilter === "all"}<span class="player" class:me={r.slotMe}>{r.slot}</span>{/if}
              {#if !collapse}from <span class="player" class:me={r.senderMe}>{r.sender}</span> · {r.location}{/if}
            </div>
          {/if}
        </li>
      {:else}
        <li class="empty">No items received yet.</li>
      {/each}
    </ul>
  {:else}
  <div class="scroll">
    <table class="cols" style:min-width="{layout.total(available)}px">
      <colgroup>
        {#each cols as c (c.key)}<col style:width="{layout.width(c.key)}px" />{/each}
        <col />
      </colgroup>
      <thead>
        <tr>
          {#each cols as c (c.key)}
            <th>
              <span class="th-label">{c.label}</span>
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
        {#each rows as r (r.key)}
          <tr>
            {#each cols as c (c.key)}
              {#if c.key === "slot"}<td><span class="player" class:me={r.slotMe}>{r.slot}</span></td>
              {:else if c.key === "item"}<td><span class={itemClass(r.flags)}>{r.item}</span>{#if r.count > 1}<span class="count"> ×{r.count}</span>{/if}</td>
              {:else if c.key === "from"}<td><span class="player" class:me={r.senderMe}>{r.sender}</span></td>
              {:else}<td class="location">{r.location}</td>{/if}
            {/each}
            <td></td>
          </tr>
        {:else}
          <tr><td colspan={cols.length + 1} class="empty">{slots.length ? "No items received yet." : "Connect a slot to see received items."}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  {/if}
</div>

<style>
  .received {
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: var(--text-md);
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .count {
    margin-left: 0.3em;
    color: var(--text-dim);
  }
</style>
