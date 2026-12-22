// Checks the user has chosen to skip: shown grayed like checked ones, and
// left out of what is still to do, until unmarked. Kept per seed and slot
// name in this app's storage, so they last across restarts and reconnects.

import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { ap } from "./ap/store.svelte";
import { relay } from "./relay/store.svelte";
import type { SlotId } from "./ap/types";

const KEY = "brigantine.skipped";

class Skips {
  private marks = new SvelteMap<string, SvelteSet<number>>();

  constructor() {
    try {
      const s: Record<string, number[]> = JSON.parse(localStorage.getItem(KEY) ?? "{}");
      for (const [k, ids] of Object.entries(s)) if (Array.isArray(ids) && ids.length) this.marks.set(k, new SvelteSet(ids));
    } catch {
      // Unreadable: start with none.
    }
  }

  /** The seed and slot a slot's marks are kept under; null before the room
   *  is known. */
  private key(slot: SlotId): string | null {
    const seed = ap.room?.seed ?? relay.seed;
    const name = slot < 0 ? relay.player(slot)?.name : ap.slots.find((s) => s.id === slot)?.name;
    return seed && name ? `${seed}:${name}` : null;
  }

  has(slot: SlotId | null, location: number): boolean {
    if (slot == null) return false;
    const k = this.key(slot);
    return !!k && !!this.marks.get(k)?.has(location);
  }

  /** Marks a check skipped, or unmarks it. */
  set(slot: SlotId, location: number, skipped: boolean) {
    const k = this.key(slot);
    if (!k) return;
    let ids = this.marks.get(k);
    if (skipped) {
      if (!ids) this.marks.set(k, (ids = new SvelteSet()));
      ids.add(location);
    } else {
      ids?.delete(location);
      if (ids && !ids.size) this.marks.delete(k);
    }
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries([...this.marks].map(([key, s]) => [key, [...s]]))));
  }
}

export const skips = new Skips();
