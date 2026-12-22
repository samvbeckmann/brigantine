// Universal Tracker state: the bridge's status and each slot's logic.

import { utClient } from "./client";
import { ap } from "../ap/store.svelte";
import { apClient } from "../ap/client";
import { prefs } from "../prefs.svelte";
import { announcement, relay } from "../relay/store.svelte";
import type { SlotLogic, UtSnapshot, UtStatus } from "./types";

/** How soon after a pickup a logic change still counts as its doing. */
const PICKUP_WINDOW_MS = 15_000;

class UtStore {
  status: UtStatus | null = $state.raw(null);
  slots: Record<string, SlotLogic> = $state.raw({});
  /** Slots that show the player's position → a counter bumped on each move. */
  positions: Record<string, number> = $state.raw({});
  error: string | null = $state(null);
  private started = false;

  async start() {
    if (this.started) return;
    this.started = true;
    await utClient.subscribe((s) => this.set(s));
    this.set(await utClient.snapshot());
  }

  /** Each slot's checks fully in logic, as last seen. */
  private inLogic = new Map<string, Set<number>>();

  private set(s: UtSnapshot) {
    this.status = s.status;
    this.announce(s.slots);
    this.slots = s.slots;
    this.positions = s.positions ?? {};
  }

  /** After a pickup, says in the feed how many checks it put in logic.
   *  Changes with no pickup just before (connecting, a new YAML, the
   *  bridge restarting) only update what was seen. A relay that announces
   *  is told instead, and says it to everyone. */
  private announce(slots: Record<string, SlotLogic>) {
    const now = Date.now();
    for (const [key, logic] of Object.entries(slots)) {
      if (!logic.ok) continue;
      const ids = new Set(logic.locations.filter((l) => !l.glitched).map((l) => l.id));
      const before = this.inLogic.get(key);
      this.inLogic.set(key, ids);
      const slot = Number(key);
      let added = 0;
      if (before && now - (ap.lastPickup[slot] ?? 0) <= PICKUP_WINDOW_MS) {
        for (const id of ids) if (!before.has(id)) added++;
      }
      const s = ap.connected.find((s) => s.id === slot);
      if (s && s.team !== null && s.slot !== null) {
        relay.report({
          team: s.team,
          slot: s.slot,
          in_logic: ids.size,
          breaks: logic.locations.length - ids.size,
          out: logic.out_of_logic.length,
          goal: logic.goal,
          new: added,
          items: ap.received[slot]?.length ?? 0,
        });
      }
      if (!added || relay.announces) continue;
      const what = `${added} new ${added === 1 ? "check" : "checks"}`;
      ap.addLocal("logic", slot, announcement(ap.slotName(slot), added, true));
      if (prefs.announceLogic) this.say(slot, what);
    }
    for (const key of this.inLogic.keys()) if (!(key in slots)) this.inLogic.delete(key);
  }

  /** Posts the news in the room's chat: as the slot itself when it is
   *  connected (chat already shows its name), else as the first of the
   *  user's own connected slots, naming it. */
  private say(slot: number, what: string) {
    const own = ap.connected.find((s) => s.id === slot);
    const sender = own ?? ap.connected.find((s) => s.me) ?? ap.connected[0];
    if (!sender) return;
    const text = own ? `${what} in logic!` : `${ap.slotName(slot)} has ${what} in logic!`;
    apClient.say(sender.id, text).catch(() => {});
  }

  private async act(f: () => Promise<void>) {
    try {
      this.error = null;
      await f();
    } catch (e) {
      this.error = String(e);
    }
  }

  installBridge() {
    return this.act(() => utClient.installBridge());
  }

  restart() {
    return this.act(() => utClient.start());
  }

  refresh() {
    return this.act(() => utClient.refresh());
  }
}

export const ut = new UtStore();
