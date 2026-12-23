// A scripted stand-in for the Rust session, used only when the frontend runs
// in a plain browser (`npm run dev`). Connecting any slot name joins a fake
// four-player room that keeps sending items, so every panel has data.

import type { ApClient } from "./client";
import type { HintView, LogEntry, Part, ReceivedView, Snapshot, SlotId, SlotView, UiEvent } from "./types";

const PLAYERS = [
  { slot: 1, name: "Cassian", game: "Monster Hunter World" },
  { slot: 2, name: "Dave", game: "Pokemon XD Gale of Darkness" },
  { slot: 3, name: "Mal", game: "Outer Wilds" },
  { slot: 4, name: "Nix", game: "Yu-Gi-Oh! Forbidden Memories" },
];
const ITEMS: [string, number][] = [
  ["Translator", 1],
  ["Scout", 1],
  ["Rathalos Scale", 0],
  ["Ultra Ball", 2],
  ["Silent Running Mode", 1],
  ["Blue-Eyes White Dragon", 2],
  ["Ice Trap", 4],
  ["Potion", 0],
];
const LOCATIONS = [
  "Ember Twin: Lakebed Cave",
  "Ancient Forest: Hunt a Great Jagras",
  "Phenac City: Mayor's Gift",
  "Duelist: Seto Drop",
  "Timber Hearth: Village Elevator",
];

export function createDemoClient(): ApClient {
  let listener: ((e: UiEvent) => void) | null = null;
  let nextId = 1;
  let nextMsg = 1;
  const slots = new Map<SlotId, SlotView>();
  const log: LogEntry[] = [];
  const hints = new Map<SlotId, HintView[]>();
  const received = new Map<SlotId, ReceivedView[]>();
  let timer: ReturnType<typeof setInterval> | undefined;

  const emit = (e: UiEvent) => listener?.(e);
  const pick = <T>(a: T[]) => a[Math.floor(Math.random() * a.length)];
  const mySlots = () => new Set([...slots.values()].filter((s) => s.me).map((s) => s.slot));
  const player = (slot: number): Part => {
    const p = PLAYERS[slot - 1];
    return { type: "player", text: p.name, me: mySlots().has(slot) };
  };

  function message(slot: SlotId, kind: LogEntry["kind"], parts: Part[], personal = false) {
    const entry: LogEntry = { id: nextMsg++, time: Date.now(), kind, parts, personal, slot };
    log.push(entry);
    emit({ kind: "message", entry });
  }

  function room() {
    emit({
      kind: "room",
      seed: "demo",
      server_version: "0.6.8",
      hint_cost: 5,
      players: PLAYERS.map((p) => ({ team: 0, slot: p.slot, name: p.name, game: p.game, me: mySlots().has(p.slot), status: mySlots().has(p.slot) ? 20 : p.slot % 3 === 0 ? 30 : 0 })),
    });
  }

  function tick() {
    const ids = [...slots.keys()].filter((id) => slots.get(id)!.status.state === "connected");
    if (!ids.length) return;
    const from = pick(PLAYERS).slot;
    const to = pick(PLAYERS).slot;
    const [item, flags] = pick(ITEMS);
    const loc = pick(LOCATIONS);
    const mine = mySlots();
    message(
      ids[0],
      "item",
      [player(from), { type: "text", text: " sent " }, { type: "item", text: item, flags }, { type: "text", text: " to " }, player(to), { type: "text", text: " (" }, { type: "location", text: loc }, { type: "text", text: ")" }],
      mine.has(from) || mine.has(to),
    );
    for (const id of ids) {
      const s = slots.get(id)!;
      if (s.slot === to) {
        const list = received.get(id)!;
        const r: ReceivedView = { index: list.length, item, flags, sender: PLAYERS[from - 1].name, sender_me: mine.has(from), location: loc };
        list.push(r);
        emit({ kind: "received", slot: id, items: [r], reset: false });
      }
      if (s.slot === from) {
        s.checked = Math.min(s.total, s.checked + 1);
        emit({ kind: "slot", ...s });
      }
    }
    if (Math.random() < 0.15) message(ids[0], "chat", [player(pick(PLAYERS).slot), { type: "text", text: ": anyone have the Scout?" }]);
  }

  return {
    async snapshot(): Promise<Snapshot> {
      return {
        slots: [...slots.values()],
        room: null,
        log: [...log],
        hints: Object.fromEntries([...hints].map(([k, v]) => [String(k), v])),
        received: Object.fromEntries([...received].map(([k, v]) => [String(k), v])),
      };
    },
    async subscribe(onEvent) {
      listener = onEvent;
      return () => (listener = null);
    },
    async setMe(id, me) {
      const s = slots.get(id);
      if (s) s.me = me;
      return this.snapshot();
    },
    async connect(server, name, _password, me) {
      if (!server.trim() || !name.trim()) throw new Error("enter a server address and a slot name");
      const p = PLAYERS.find((p) => p.name.toLowerCase() === name.trim().toLowerCase());
      const id = nextId++;
      const view: SlotView = { id, name, status: { state: "connecting" }, team: null, slot: null, game: null, hint_points: 0, checked: 0, total: 0, me };
      slots.set(id, view);
      emit({ kind: "slot", ...view });
      setTimeout(() => {
        if (!slots.has(id)) return;
        if (!p) {
          view.status = { state: "disconnected", error: `connection refused: no slot named "${name}" in this room` };
          message(id, "local", [{ type: "text", text: `${name}: ${view.status.error}` }]);
          emit({ kind: "slot", ...view });
          return;
        }
        Object.assign(view, { status: { state: "connected" }, team: 0, slot: p.slot, game: p.game, hint_points: 3, checked: 12, total: 121 });
        received.set(id, []);
        hints.set(id, [
          { receiving: p.name, receiving_me: true, finding: "Nix", finding_me: false, item: "Translator", item_flags: 1, location: "Duelist: Seto Drop", entrance: "", found: false, status: 30, receiving_player: p.slot, finding_player: 4, location_id: 1, can_update: true },
          { receiving: "Dave", receiving_me: false, finding: p.name, finding_me: true, item: "Ultra Ball", item_flags: 2, location: LOCATIONS[0], entrance: "Hidden Path", found: false, status: 0, receiving_player: 3, finding_player: p.slot, location_id: 2, can_update: false },
          { receiving: p.name, receiving_me: true, finding: "Cassian", finding_me: false, item: "Potion", item_flags: 0, location: LOCATIONS[1], entrance: "", found: true, status: 40, receiving_player: p.slot, finding_player: 1, location_id: 3, can_update: false },
        ]);
        message(id, "local", [{ type: "text", text: `Connected as ${p.name} (slot ${p.slot}, ${p.game}).` }]);
        room();
        emit({ kind: "slot", ...view });
        emit({ kind: "hints", slot: id, hints: hints.get(id)! });
        message(id, "system", [{ type: "text", text: `${p.name} (Team #1) tracking ${p.game} has joined. Client(0.6.0), ['Tracker', 'Brigantine'].` }]);
        timer ??= setInterval(tick, 1500);
      }, 400);
      return id;
    },
    async disconnect(id) {
      const s = slots.get(id);
      if (!s) return;
      s.status = { state: "disconnected", error: null };
      emit({ kind: "slot", ...s });
    },
    async reconnect(id) {
      const s = slots.get(id);
      if (!s) return;
      s.status = { state: "connected" };
      emit({ kind: "slot", ...s });
    },
    async setServer() {
      for (const s of slots.values()) {
        s.status = { state: "connected" };
        emit({ kind: "slot", ...s });
      }
    },
    async remove(id) {
      slots.delete(id);
      hints.delete(id);
      received.delete(id);
      emit({ kind: "slot_removed", id });
      if (!slots.size && timer) {
        clearInterval(timer);
        timer = undefined;
      }
    },
    async say(id, text) {
      const s = slots.get(id);
      if (!s || s.status.state !== "connected") throw new Error("that slot is not connected");
      message(id, text.startsWith("!") ? "command" : "chat", [{ type: "player", text: s.name, me: true }, { type: "text", text: `: ${text}` }]);
    },
    async updateHint(id, player, location, status) {
      const list = hints.get(id);
      const h = list?.find((h) => h.finding_player === player && h.location_id === location);
      if (!h) return;
      h.status = status;
      emit({ kind: "hints", slot: id, hints: [...list!] });
    },
  };
}
