// How many checks each hinted item would put in logic if it arrived now. For
// the slots connected here, Universal Tracker tries the items one at a time in
// the background, again whenever a slot's items or logic change. The relay
// does the same for every slot it has logic for.

import { untrack } from "svelte";
import { ap } from "../ap/store.svelte";
import { ITEM_FLAGS, type HintView } from "../ap/types";
import { relay, relaySlotId } from "../relay/store.svelte";
import { utClient } from "./client";
import { ut } from "./store.svelte";

/** Lets a burst of received items settle first. */
const SETTLE_MS = 400;

interface Wanted {
  slot: number;
  /** What the counts depend on: they stand while it is the same. */
  basis: string;
  items: string[];
}

class Opens {
  /** By slot id, then item name. The last known count stays until its new one. */
  private counts: Record<string, Record<string, number>> = $state({});
  private done = new Map<number, { basis: string; items: Set<string> }>();
  private run = 0;
  private started = false;

  start() {
    if (this.started) return;
    this.started = true;
    $effect.root(() => {
      const wanted = $derived(JSON.stringify(ut.status?.state === "ready" ? this.wanted() : []));
      $effect(() => {
        const list: Wanted[] = JSON.parse(wanted);
        const run = ++this.run;
        const t = setTimeout(() => untrack(() => this.count(list, run)), SETTLE_MS);
        return () => clearTimeout(t);
      });
    });
  }

  /** 0 when the item opens nothing, or it is not known. */
  of(h: HintView): number {
    if (h.found) return 0;
    const team = (h as { team?: number }).team;
    const s = ap.connected.find((s) => s.slot === h.receiving_player && (team === undefined || s.team === team));
    const own = s && this.counts[s.id]?.[h.item];
    if (own !== undefined) return own;
    const t = team ?? ap.connected.find((s) => s.team !== null)?.team ?? 0;
    return relay.opens[relaySlotId({ team: t, slot: h.receiving_player })]?.[h.item] ?? 0;
  }

  private wanted(): Wanted[] {
    const out: Wanted[] = [];
    for (const s of ap.connected) {
      const logic = ut.slots[String(s.id)];
      if (!logic?.ok) continue;
      const items = new Set<string>();
      for (const h of ap.hints[s.id] ?? []) {
        if (h.receiving_player === s.slot && !h.found && h.item_flags & ITEM_FLAGS.progression) items.add(h.item);
      }
      const basis = [ap.received[s.id]?.length ?? 0, logic.locations.length, logic.locations.filter((l) => l.glitched).length, logic.out_of_logic.length].join();
      out.push({ slot: s.id, basis, items: [...items].sort() });
    }
    return out;
  }

  private async count(list: Wanted[], run: number) {
    for (const id of Object.keys(this.counts)) if (!list.some((w) => String(w.slot) === id)) delete this.counts[id];
    for (const id of this.done.keys()) if (!list.some((w) => w.slot === id)) this.done.delete(id);
    for (const { slot, basis, items } of list) {
      let done = this.done.get(slot);
      if (done?.basis !== basis) this.done.set(slot, (done = { basis, items: new Set() }));
      this.counts[slot] ??= {};
      for (const item of items) {
        if (done.items.has(item)) continue;
        let n = 0;
        try {
          n = await utClient.opens(slot, item);
        } catch {
          // Not an item this world can make, or the bridge stopped: no number.
        }
        // Something changed meanwhile, and a newer run has it.
        if (run !== this.run) return;
        this.counts[slot][item] = n;
        done.items.add(item);
      }
    }
  }
}

export const opens = new Opens();

/** For a check's row: the number and its tooltip, when there is one. */
export function opensMark(h: HintView | undefined): { n: number; label: string } | null {
  const n = h ? opens.of(h) : 0;
  return h && n ? { n, label: `${h.item}: ${n} more check${n === 1 ? "" : "s"} in logic for ${h.receiving}` } : null;
}

export const opensLabel = (n: number, player: string) => `Would put ${n} more check${n === 1 ? "" : "s"} in logic for ${player}`;
