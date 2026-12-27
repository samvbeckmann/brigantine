// Mirrors the serialized types in crates/brigantine-ap/src/session.rs and
// connection.rs.

export type SlotId = number;

export type Part =
  | { type: "text"; text: string }
  | { type: "player"; text: string; me: boolean }
  | { type: "item"; text: string; flags: number }
  | { type: "location"; text: string }
  | { type: "entrance"; text: string }
  | { type: "color"; text: string; color: string }
  | { type: "hint_status"; text: string; status: number };

/** "logic" lines are the app's own: checks a pickup put in logic. */
export type MessageKind = "chat" | "item" | "hint" | "system" | "command" | "local" | "death_link" | "logic";

export interface LogEntry {
  id: number;
  time: number;
  kind: MessageKind;
  parts: Part[];
  personal: boolean;
  slot: SlotId;
}

export type ConnStatus =
  | { state: "connecting" }
  | { state: "authenticating" }
  | { state: "connected" }
  | { state: "reconnecting"; in_secs: number; error: string }
  | { state: "disconnected"; error: string | null };

export interface SlotView {
  id: SlotId;
  name: string;
  status: ConnStatus;
  team: number | null;
  slot: number | null;
  game: string | null;
  hint_points: number;
  checked: number;
  total: number;
  /** The user plays this slot; other connected slots are only tracked. */
  me: boolean;
}

export interface PlayerView {
  team: number;
  slot: number;
  name: string;
  game: string;
  me: boolean;
  /** Client status (CLIENT_STATUS), once the server has said. */
  status: number | null;
}

/** Archipelago's ClientStatus values. */
export const CLIENT_STATUS_LABEL: Record<number, string> = {
  0: "Not connected",
  5: "Connected",
  10: "Ready",
  20: "Playing",
  30: "Goal reached",
};

export interface RoomView {
  seed: string;
  server_version: string | null;
  hint_cost: number;
  players: PlayerView[];
}

export interface HintView {
  receiving: string;
  receiving_me: boolean;
  finding: string;
  finding_me: boolean;
  item: string;
  item_flags: number;
  location: string;
  entrance: string;
  found: boolean;
  status: number;
  receiving_player: number;
  finding_player: number;
  location_id: number;
  can_update: boolean;
}

/** The hint on one of a slot's own locations, whether or not the slot is
 *  marked as "you" (`finding_me` is only about that mark). */
export function hintOnOwn(hints: HintView[] | undefined, slot: SlotView | null | undefined, location: number): HintView | undefined {
  return slot ? hints?.find((h) => h.finding_player === slot.slot && h.location_id === location) : undefined;
}

export interface ReceivedView {
  index: number;
  item: string;
  flags: number;
  sender: string;
  sender_me: boolean;
  location: string;
}

export type UiEvent =
  | ({ kind: "slot" } & SlotView)
  | { kind: "slot_removed"; id: SlotId }
  | ({ kind: "room" } & RoomView)
  | { kind: "message"; entry: LogEntry }
  | { kind: "hints"; slot: SlotId; hints: HintView[] }
  | { kind: "received"; slot: SlotId; items: ReceivedView[]; reset: boolean };

export interface Snapshot {
  slots: SlotView[];
  room: RoomView | null;
  log: LogEntry[];
  hints: Record<string, HintView[]>;
  received: Record<string, ReceivedView[]>;
}

export const HINT_STATUS = {
  unspecified: 0,
  no_priority: 10,
  avoid: 20,
  priority: 30,
  found: 40,
} as const;

export const HINT_STATUS_LABEL: Record<number, string> = {
  0: "Unspecified",
  10: "No Priority",
  20: "Avoid",
  30: "Priority",
  40: "Found",
};

export const ITEM_FLAGS = { progression: 1, useful: 2, trap: 4 } as const;

/** CSS class for an item's classification, matching Archipelago's colors. */
export function itemClass(flags: number): string {
  if (flags & ITEM_FLAGS.trap) return "item-trap";
  if (flags & ITEM_FLAGS.progression) return "item-progression";
  if (flags & ITEM_FLAGS.useful) return "item-useful";
  return "item-filler";
}

/** The classification in a word, matching itemClass. */
export function itemKind(flags: number): string {
  if (flags & ITEM_FLAGS.trap) return "Trap";
  if (flags & ITEM_FLAGS.progression) return "Progression";
  if (flags & ITEM_FLAGS.useful) return "Useful";
  return "Filler";
}

export function partsText(parts: Part[]): string {
  return parts.map((p) => p.text).join("");
}
