// Reactive copy of the Archipelago session for the panels. Filled from a
// snapshot at startup, then kept current from `ap-event`s.

import { apClient } from "./client";
import type { HintView, LogEntry, MessageKind, Part, ReceivedView, RoomView, SlotId, SlotView, Snapshot, UiEvent } from "./types";

const LOG_LIMIT = 5000;

class ApStore {
  slots: SlotView[] = $state([]);
  room: RoomView | null = $state(null);
  log: LogEntry[] = $state([]);
  hints: Record<SlotId, HintView[]> = $state({});
  received: Record<SlotId, ReceivedView[]> = $state({});
  /** The slot chat messages are sent as. */
  chatAs: SlotId | null = $state(null);

  connected = $derived(this.slots.filter((s) => s.status.state === "connected"));

  /** Hints from every slot, without duplicates (a hint between two of the
   *  user's slots is listed by both). */
  allHints = $derived.by(() => {
    const seen = new Map<string, { hint: HintView; slot: SlotId }>();
    for (const [slot, list] of Object.entries(this.hints)) {
      for (const hint of list) {
        const key = `${hint.finding_player}:${hint.location_id}`;
        const prev = seen.get(key);
        // Prefer the copy from the receiving slot: only it may change the status.
        if (!prev || (hint.can_update && !prev.hint.can_update)) seen.set(key, { hint, slot: Number(slot) });
      }
    }
    return [...seen.values()];
  });

  private started = false;

  async start() {
    if (this.started) return;
    this.started = true;
    // Subscribe first so nothing between the snapshot and the subscription is lost;
    // events that duplicate the snapshot are harmless.
    await apClient.subscribe((e) => this.apply(e));
    this.load(await apClient.snapshot());
  }

  /** What a hint costs a slot, as the server works it out; 0 when free. */
  hintCost(slot: SlotView): number {
    const pct = this.room?.hint_cost ?? 0;
    return pct <= 0 ? 0 : Math.max(1, Math.floor((pct * slot.total) / 100));
  }

  /** Marks a slot as the user's own or only tracked. Past messages are
   *  marked again too, so everything is reloaded. */
  async setMe(id: SlotId, me: boolean) {
    this.load(await apClient.setMe(id, me));
  }

  private load(snap: Snapshot) {
    this.slots = snap.slots;
    this.room = snap.room;
    this.log = snap.log;
    this.hints = Object.fromEntries(Object.entries(snap.hints).map(([k, v]) => [Number(k), v]));
    this.received = Object.fromEntries(Object.entries(snap.received).map(([k, v]) => [Number(k), v]));
    this.fixChatAs();
  }

  /** When each slot last received items (not a reconnect's full list). */
  lastPickup: Record<SlotId, number> = {};
  private localId = -1;

  /** Adds a line of the app's own to the log; negative ids keep it apart
   *  from the server's. */
  addLocal(kind: MessageKind, slot: SlotId, parts: Part[], personal = true) {
    this.log.push({ id: this.localId--, time: Date.now(), kind, parts, personal, slot });
    if (this.log.length > LOG_LIMIT) this.log.splice(0, this.log.length - LOG_LIMIT);
  }

  slotName(id: SlotId): string {
    return this.slots.find((s) => s.id === id)?.name ?? `#${id}`;
  }

  private fixChatAs() {
    if (!this.connected.some((s) => s.id === this.chatAs)) this.chatAs = this.connected[0]?.id ?? null;
  }

  apply(e: UiEvent) {
    switch (e.kind) {
      case "slot": {
        const { kind: _, ...view } = e;
        const i = this.slots.findIndex((s) => s.id === view.id);
        if (i >= 0) this.slots[i] = view;
        else this.slots.push(view);
        this.fixChatAs();
        break;
      }
      case "slot_removed":
        this.slots = this.slots.filter((s) => s.id !== e.id);
        delete this.hints[e.id];
        delete this.received[e.id];
        if (!this.slots.length) this.room = null;
        this.fixChatAs();
        break;
      case "room": {
        const { kind: _, ...room } = e;
        this.room = room;
        break;
      }
      case "message":
        this.log.push(e.entry);
        if (this.log.length > LOG_LIMIT) this.log.splice(0, this.log.length - LOG_LIMIT);
        break;
      case "hints":
        this.hints[e.slot] = e.hints;
        break;
      case "received":
        if (e.reset || !this.received[e.slot]) this.received[e.slot] = e.items;
        else {
          this.received[e.slot].push(...e.items);
          if (e.items.length) this.lastPickup[e.slot] = Date.now();
        }
        break;
    }
  }
}

export const ap = new ApStore();
