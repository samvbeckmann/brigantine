// The room's Brigantine Relay (crates/brigantine-relay): an always-on
// tracker that records the room's history. Its link is pasted in Options and
// remembered per seed. Over one live socket it gives the feed from before
// this app connected and every player's counts, so the app needs no tracker
// logins to other players' slots.

import { ap } from "../ap/store.svelte";
import { partsText, type HintView, type LogEntry, type MessageKind, type Part, type ReceivedView, type SlotId } from "../ap/types";
import type { Explanation, SlotLogic, UtLocation } from "../ut/types";

export interface RelayPlayer {
  team: number;
  slot: number;
  name: string;
  game: string;
  checks: number;
  total: number | null;
  items: number;
  /** Deathlinks this player sent. */
  deaths: number;
  last_check: number | null;
  goal: boolean;
  /** How much is in logic; `missing` when the relay can't tell. Absent
   *  until something has worked it out. */
  logic?: RelayLogic | null;
  /** The color they picked, if they did. */
  color?: string;
}

export interface RelayLogic {
  /** The relay's own Universal Tracker, or the app of someone playing. */
  source: "relay" | "app";
  missing?: "yaml" | "failed";
  in_logic?: number;
  breaks?: number;
  out?: number;
  goal?: "in" | "break" | null;
}

/** One slot's logic as this app works it out, for relays that can't. */
export interface LogicReport {
  team: number;
  slot: number;
  in_logic: number;
  breaks: number;
  out: number;
  goal: "in" | "break" | null;
  /** How many checks a pickup just put in logic; 0 for a plain update. */
  new: number;
  /** Items the slot has, which tells pickups apart. */
  items: number;
}

export interface RelayStatus {
  state: "connecting" | "following" | "sleeping" | "reconnecting" | "archived" | "paused" | "failed" | "idle";
  error?: string;
}

/** "Mal has 3 new checks in logic", from the relay. */
interface Announcement {
  id: number;
  time: number;
  team: number;
  slot: number;
  kind: "announce";
  data: { new: number };
}

/** "Mal is in go mode", from the relay. */
interface GoMode {
  id: number;
  time: number;
  team: number;
  slot: number;
  kind: "go";
}

interface RelayLine {
  id: number;
  time: number;
  kind: "message";
  data: { kind: MessageKind; parts: Part[] };
}

/** What the graph is drawn from. */
export type HistoryEvent = { id: number; time: number; team?: number; slot?: number } & (
  | { kind: "check"; data: { list: { id: number; name: string }[]; late?: boolean } }
  | { kind: "deathlink"; data: { source: string | null; cause: string | null } }
  | { kind: "goal"; data: { late?: boolean } }
  /** A slot's counts, whenever they change; none when the relay can't tell. */
  | { kind: "logic"; data: { in_logic?: number } }
  /** The relay was away, in milliseconds. */
  | { kind: "gap"; data: { start: number; end: number } }
);

interface RelayItem {
  index: number;
  name: string;
  flags: number;
  /** The slot that found it; 0 when the server gave it. */
  from: number;
  from_name: string;
  location_name: string;
}

/** A hint as it is now; a later one for the same check replaces it. */
interface RelayHint {
  item: string;
  flags: number;
  to: number;
  to_name: string;
  from: number;
  from_name: string;
  location: number;
  location_name: string;
  entrance: string;
  found: boolean;
  status: number;
}

/** Items are only asked for when `alone`; the app has its own. */
type Belongings = { id: number; time: number; team: number; slot: number } & (
  | { kind: "item"; data: { list: RelayItem[] } }
  | { kind: "hint"; data: { list: RelayHint[] } }
);

type RelayEvent = RelayLine | Announcement | GoMode | HistoryEvent | Belongings;

type FromRelay =
  | { type: "hello"; room: { id: number; seed: string; trimmed?: number | null }; status: RelayStatus; players: RelayPlayer[]; now: number; announces?: boolean; colors?: boolean; lists?: boolean; opens?: boolean }
  | { type: "events"; events: RelayEvent[]; more: boolean }
  | { type: "players"; players: RelayPlayer[] }
  | { type: "status"; status: RelayStatus }
  | { type: "logic"; team: number; slot: number; logic: RelayList | null }
  /** Every slot's hinted items that would put checks in logic; the whole
   *  list each time. */
  | { type: "opens"; opens: { team: number; slot: number; items: Record<string, number> }[] }
  | { type: "explained"; id: number; result?: Explanation; error?: string }
  | { type: "error"; error: string; denied: boolean };

/** A slot's full logic: check ids by standing. `names` ([id, name, region])
 *  has only the checks not named before on this connection. */
type RelayList =
  | { ok: false; needs_yaml: boolean }
  | {
      ok: true;
      names: [number, string, string][];
      in: number[];
      breaks: number[];
      out: number[];
      checked: number[];
      hinted: number[];
      excluded: number[];
      unconnected: [string, string][];
      goal: "in" | "break" | null;
    };

/** The id a player's slot goes by when only the relay follows it. Real ids
 *  are never negative. */
export const relaySlotId = (p: { team: number; slot: number }): SlotId => -1 - (p.team * 100_000 + p.slot);

const storageKey = (seed: string) => `brigantine.relay.${seed}`;
/** How much of the earlier feed to load. */
const BACKLOG = 3000;
/** The relay sends a sign of life every 30 seconds. */
const SILENCE_MS = 75_000;
const RETRY_MS = [2_000, 5_000, 15_000, 60_000];
/** A line this new may still be on its way over the app's own connection. */
const FRESH_MS = 10_000;
/** How far apart the two copies of one line can be stamped. */
const SAME_MS = 120_000;

/** `https://host/r/<room>#<token>` as the live socket's address and token. */
export function parseLink(link: string): { socket: string; token: string } | null {
  const m = /^(https?):\/\/([^/#?]+)((?:\/[^/#?]+)*)\/r\/(\d+)#([0-9a-f]+)$/i.exec(link.trim());
  if (!m) return null;
  const [, scheme, host, path, room, token] = m;
  return { socket: `${scheme.toLowerCase() === "https" ? "wss" : "ws"}://${host}${path}/v1/rooms/${room}/live`, token };
}

/** The feed's line for a player entering go mode. */
export function goAnnouncement(player: string, me: boolean): Part[] {
  return [
    { type: "player", text: player, me },
    { type: "text", text: " is in " },
    { type: "color", text: "go mode", color: "bold" },
    { type: "text", text: "!" },
  ];
}

/** The feed's line for a pickup that put `added` checks in logic. */
export function announcement(player: string, added: number, me: boolean): Part[] {
  return [
    { type: "player", text: player, me },
    { type: "text", text: " has " },
    { type: "color", text: `${added} new ${added === 1 ? "check" : "checks"}`, color: "bold" },
    { type: "text", text: " in logic!" },
  ];
}

const lineKey = (kind: string, parts: Part[]) => `${kind}\n${partsText(parts)}`;

class RelayStore {
  link = $state("");
  /** off: no link; failed: retrying, unless `denied`. */
  state: "off" | "connecting" | "live" | "failed" = $state("off");
  error: string | null = $state(null);
  status: RelayStatus | null = $state(null);
  players: RelayPlayer[] = $state([]);

  /** The relay knows everyone's progress (or is about to), so the app
   *  need not log in to other players' slots for it. */
  covers = $derived(
    this.state === "connecting" || (this.state === "live" && (this.status?.state === "following" || this.status?.state === "connecting")),
  );

  /** This relay can announce new checks in logic (older ones can't). */
  #canAnnounce = $state(false);

  /** The relay announces new checks in logic, so the app must not. */
  announces = $derived(this.state === "live" && this.status?.state === "following" && this.#canAnnounce);

  /** This relay keeps the colors players pick. */
  hasColors = $state(false);

  /** This relay shares full logic lists, not only counts. */
  hasLists = $state(false);
  /** This relay counts what hinted items would put in logic. */
  hasOpens = $state(false);
  /** Those counts, by relaySlotId, then item name; only the ones over 0. */
  opens: Record<number, Record<string, number>> = $state.raw({});
  /** The room is long over, and the relay kept only its graph and stats. */
  trimmed = $state(false);
  /** Full logic, by relaySlotId, of the slots asked for with `show`; null
   *  when the relay has none. Absent until it answers. */
  lists: Record<number, SlotLogic | null> = $state.raw({});
  /** The slots each reader shows. */
  #shown = new Map<string, SlotId[]>();
  /** Check names so far, per slot shown on this connection. */
  #names = new Map<SlotId, Map<number, [string, string]>>();
  #asked = new Map<number, { resolve: (e: Explanation) => void; reject: (e: Error) => void }>();
  #questions = 0;

  /** The latest logic this app worked out, per "team:slot". */
  #reports = new Map<string, LogicReport>();

  /** Lines only the relay has, oldest first. */
  #lines: RelayLine[] = $state.raw([]);

  /** Every check, deathlink, goal, gap and in-logic count so far, in order. */
  history: HistoryEvent[] = $state.raw([]);

  /** Items each player received, in order, by relaySlotId; when `alone`. */
  #items: Record<number, RelayItem[]> = $state.raw({});
  /** Hints by "team:finder:location". */
  #hints: ReadonlyMap<string, RelayHint & { team: number }> = $state.raw(new Map());

  /** The slot of whoever is looking, when `alone`. */
  me = $derived.by(() => (this.alone ? (this.players.find((p) => p.name === this.you) ?? null) : null));

  received: Record<number, ReceivedView[]> = $derived(
    Object.fromEntries(
      Object.entries(this.#items).map(([id, list]) => {
        const mine = this.me && Math.floor((-1 - Number(id)) / 100_000) === this.me.team ? this.me.slot : null;
        return [id, list.map((i) => ({ index: i.index, item: i.name, flags: i.flags, sender: i.from_name, sender_me: i.from === mine, location: i.location_name }))];
      }),
    ),
  );

  /** Every player's hints; none can be changed from here. */
  hints: (HintView & { team: number })[] = $derived.by(() => {
    const me = this.alone ? (this.me ? [this.me] : []) : (ap.room?.players.filter((p) => p.me) ?? []);
    const mine = (team: number, slot: number) => me.some((p) => p.team === team && p.slot === slot);
    return [...this.#hints.values()].map((h) => {
      return {
        team: h.team,
        receiving: h.to_name,
        receiving_me: mine(h.team, h.to),
        finding: h.from_name,
        finding_me: mine(h.team, h.from),
        item: h.item,
        item_flags: h.flags,
        location: h.location_name,
        entrance: h.entrance,
        found: h.found,
        status: h.status,
        receiving_player: h.to,
        finding_player: h.from,
        location_id: h.location,
        can_update: false,
      };
    });
  });

  /** The app's own log with the relay's lines put in by time. */
  feed: LogEntry[] = $derived.by(() => {
    if (!this.#lines.length) return ap.log;
    const mine = new Set(this.alone ? [this.you] : ap.room?.players.filter((p) => p.me).map((p) => p.name));
    const past = this.#lines.map((e): LogEntry => {
      const parts = e.data.parts.map((p) => (p.type === "player" ? { ...p, me: mine.has(p.text) } : p));
      const personal = (e.data.kind === "item" || e.data.kind === "logic" || e.data.kind === "hint" || e.data.kind === "death_link") && parts.some((p) => p.type === "player" && p.me);
      // Far below the app's own ids, which are small in either direction.
      return { id: -1e9 - e.id, time: e.time, kind: e.data.kind, parts, personal, slot: 0 };
    });
    const out: LogEntry[] = [];
    let i = 0;
    for (const e of ap.log) {
      while (i < past.length && past[i].time < e.time) out.push(past[i++]);
      out.push(e);
    }
    return out.concat(past.slice(i));
  });

  #seed: string | null = null;
  #socket: WebSocket | null = null;
  #retry: ReturnType<typeof setTimeout> | undefined;
  #silence: ReturnType<typeof setTimeout> | undefined;
  #settling: ReturnType<typeof setTimeout> | undefined;
  #failures = 0;
  /** The last event received, to continue after. */
  #cursor: number | null = null;
  /** This clock minus the relay's. */
  #skew = 0;
  /** Lines too new to say yet whether the app has them itself. */
  #fresh: RelayLine[] = [];
  /** The app's own lines already paired with one of the relay's. */
  #paired = new Set<number>();

  /** The seed of the room connected to. */
  seed: string | null = $state(null);
  /** Opened from a link alone: any room will do, and everything comes from
   *  the relay. */
  alone = $state(false);
  /** Who is looking, by slot name, when `alone`. */
  you: string | null = $state(null);

  /** Follows a link's room without being connected to it, as the relay's own
   *  web page does. */
  open(link: string) {
    this.alone = true;
    this.link = link;
    this.#restart();
  }

  /** Back on screen after a while away, when the connection may be dead
   *  without it showing: connects again, keeping what is shown. */
  wake() {
    if (!this.link || this.state === "off" || this.#denied) return;
    this.#close();
    this.#failures = 0;
    if (this.state === "live") this.state = "connecting";
    this.#open();
  }
  #denied = false;

  /** Switches to the seed now connected (null when none is). */
  follow(seed: string | null) {
    if (seed === this.#seed) return;
    this.#seed = seed;
    this.#reports.clear();
    this.link = seed ? (localStorage.getItem(storageKey(seed)) ?? "") : "";
    this.#restart();
  }

  setLink(link: string) {
    link = link.trim();
    if (!this.#seed || (link === this.link && this.state !== "failed")) return;
    this.link = link;
    if (link) localStorage.setItem(storageKey(this.#seed), link);
    else localStorage.removeItem(storageKey(this.#seed));
    this.#restart();
  }

  /** Tells the relay a slot's logic, which it uses when it can't work out
   *  that slot itself. Kept to repeat (without the news) after a reconnect. */
  report(r: LogicReport) {
    const key = `${r.team}:${r.slot}`;
    const plain = { ...r, new: 0 };
    const last = this.#reports.get(key);
    this.#reports.set(key, plain);
    if (!r.new && last && JSON.stringify(last) === JSON.stringify(plain)) return;
    if (this.state === "live") this.#socket?.send(JSON.stringify(r));
  }

  /** Tells the relay the color picked for a slot. It comes
   *  back in `players`. */
  sendColor(team: number, slot: number, color: string) {
    if (this.state === "live" && this.hasColors) this.#socket?.send(JSON.stringify({ color: { team, slot, color } }));
  }

  /** The player a relaySlotId stands for. */
  player(id: SlotId): RelayPlayer | null {
    return this.players.find((p) => relaySlotId(p) === id) ?? null;
  }

  /** Says which slots (relaySlotIds) a reader shows, so that `lists` has
   *  them; null when it no longer needs any. */
  show(reader: string, id: SlotId | SlotId[] | null) {
    const ids = id === null ? [] : [id].flat();
    if ((this.#shown.get(reader) ?? []).join() === ids.join()) return;
    if (!ids.length) this.#shown.delete(reader);
    else this.#shown.set(reader, ids);
    this.#watch();
  }

  /** Tells the relay which slots are shown, and forgets the others. */
  #watch() {
    const ids = new Set([...this.#shown.values()].flat());
    for (const id of this.#names.keys()) if (!ids.has(id)) this.#names.delete(id);
    if (Object.keys(this.lists).some((k) => !ids.has(Number(k)))) {
      this.lists = Object.fromEntries(Object.entries(this.lists).filter(([k]) => ids.has(Number(k))));
    }
    if (this.state !== "live" || !this.hasLists) return;
    const watch = [...ids].map((id) => [Math.floor((-1 - id) / 100_000), (-1 - id) % 100_000]);
    this.#socket?.send(JSON.stringify({ watch }));
  }

  /** Why a check is or is not in logic, for a relaySlotId. */
  explain(id: SlotId, location: number): Promise<Explanation> {
    if (this.state !== "live" || !this.hasLists) return Promise.reject(new Error("The relay can't be reached right now."));
    const question = ++this.#questions;
    return new Promise((resolve, reject) => {
      this.#asked.set(question, { resolve, reject });
      const [team, slot] = [Math.floor((-1 - id) / 100_000), (-1 - id) % 100_000];
      this.#socket?.send(JSON.stringify({ explain: { id: question, team, slot, location } }));
    });
  }

  #list(id: SlotId, l: RelayList): SlotLogic {
    const none = { slot: id, error: null, detail: null, events: [], regions: [], messages: [] };
    if (!l.ok) return { ...none, ok: false, needs_yaml: l.needs_yaml, locations: [], out_of_logic: [], checked: [], unconnected: [], goal: null };
    let names = this.#names.get(id);
    if (!names) this.#names.set(id, (names = new Map()));
    for (const [loc, name, region] of l.names) names.set(loc, [name, region]);
    const [hinted, excluded] = [new Set(l.hinted), new Set(l.excluded)];
    const of = (ids: number[], glitched = false) =>
      ids.map((loc): UtLocation => {
        const [name, region] = names.get(loc) ?? [String(loc), ""];
        return { id: loc, name, region, glitched, hinted: hinted.has(loc), excluded: excluded.has(loc) };
      });
    return {
      ...none,
      ok: true,
      needs_yaml: false,
      locations: [...of(l.in), ...of(l.breaks, true)],
      out_of_logic: of(l.out),
      checked: of(l.checked),
      unconnected: l.unconnected,
      goal: l.goal,
    };
  }

  #restart() {
    this.#close();
    clearTimeout(this.#settling);
    this.#settling = undefined;
    this.#failures = 0;
    this.#cursor = null;
    this.#fresh = [];
    this.#paired.clear();
    this.#lines = [];
    this.history = [];
    this.#items = {};
    this.#hints = new Map();
    this.players = [];
    this.#canAnnounce = false;
    this.hasColors = false;
    this.hasLists = false;
    this.hasOpens = false;
    this.opens = {};
    this.lists = {};
    this.status = null;
    this.error = null;
    this.seed = null;
    this.#denied = false;
    this.state = "off";
    if ((this.#seed || this.alone) && this.link) {
      this.state = "connecting";
      this.#open();
    }
  }

  #close() {
    clearTimeout(this.#retry);
    clearTimeout(this.#silence);
    const s = this.#socket;
    this.#socket = null;
    s?.close();
    // The next connection starts over: it names every check again.
    this.#names.clear();
    for (const a of this.#asked.values()) a.reject(new Error("The connection to the relay was lost."));
    this.#asked.clear();
  }

  #open() {
    const link = parseLink(this.link);
    if (!link) return this.#stop("That is not a relay link. It looks like https://…/r/1#…");
    let s: WebSocket;
    try {
      s = new WebSocket(link.socket);
    } catch {
      return this.#stop("That is not a relay link. It looks like https://…/r/1#…");
    }
    this.#socket = s;
    this.#listen();
    s.onopen = () => s.send(JSON.stringify({ token: link.token, since: this.#cursor, tail: BACKLOG, kinds: ["message", "announce", "go", "check", "deathlink", "goal", "gap", "logic", "hint", ...(this.alone ? ["item"] : [])] }));
    s.onmessage = (m) => {
      if (s !== this.#socket) return;
      this.#listen();
      this.#receive(JSON.parse(m.data));
    };
    s.onclose = () => s === this.#socket && this.#lost();
  }

  /** Gives up on a socket that has gone quiet. */
  #listen() {
    clearTimeout(this.#silence);
    this.#silence = setTimeout(() => this.#lost(), SILENCE_MS);
  }

  #lost() {
    this.#close();
    // A dropped connection gets one quiet try before it counts as failed.
    if (this.state === "live") this.state = "connecting";
    else {
      this.state = "failed";
      this.error = "Can't reach the relay; still trying.";
    }
    this.#retry = setTimeout(() => this.#open(), RETRY_MS[Math.min(this.#failures++, RETRY_MS.length - 1)]);
  }

  /** Stops for good, until the link changes. */
  #stop(error: string) {
    this.#denied = true;
    this.#close();
    this.state = "failed";
    this.error = error;
  }

  #receive(m: FromRelay) {
    switch (m.type) {
      case "hello":
        if (!this.alone && m.room.seed !== this.#seed) return this.#stop("That link is for a different room.");
        this.#failures = 0;
        this.#skew = Date.now() - m.now;
        this.seed = m.room.seed;
        this.status = m.status;
        this.players = m.players;
        this.error = null;
        this.state = "live";
        this.#canAnnounce = m.announces ?? false;
        this.hasColors = m.colors ?? false;
        this.hasLists = m.lists ?? false;
        this.hasOpens = m.opens ?? false;
        if (!m.opens) this.opens = {};
        this.trimmed = !!m.room.trimmed;
        if (this.#shown.size) this.#watch();
        if (m.announces) for (const r of this.#reports.values()) this.#socket?.send(JSON.stringify(r));
        break;
      case "players":
        this.players = m.players;
        break;
      case "status":
        this.status = m.status;
        break;
      case "logic": {
        const id = relaySlotId(m);
        // Not when it stopped being shown meanwhile.
        if ([...this.#shown.values()].some((ids) => ids.includes(id))) this.lists = { ...this.lists, [id]: m.logic && this.#list(id, m.logic) };
        break;
      }
      case "opens":
        this.opens = Object.fromEntries(m.opens.map((o) => [relaySlotId(o), o.items]));
        break;
      case "explained": {
        const a = this.#asked.get(m.id);
        this.#asked.delete(m.id);
        if (m.result) a?.resolve(m.result);
        else a?.reject(new Error(m.error ?? "The relay could not explain this check."));
        break;
      }
      case "events":
        this.#cursor = m.events.at(-1)?.id ?? this.#cursor;
        this.#take(m.events);
        break;
      case "error":
        if (m.denied) this.#stop("This relay link is not valid any more. Ask for a new one.");
        break;
    }
  }

  #take(events: RelayEvent[]) {
    const news: HistoryEvent[] = [];
    const said: RelayLine[] = [];
    let items: Record<number, RelayItem[]> | null = null;
    let hints: Map<string, RelayHint & { team: number }> | null = null;
    for (const e of events) {
      const time = e.time + this.#skew;
      if (e.kind === "message") this.#fresh.push({ ...e, time });
      else if (e.kind === "announce" || e.kind === "go") {
        const p = this.players.find((p) => p.team === e.team && p.slot === e.slot);
        if (p) said.push({ id: e.id, time, kind: "message", data: { kind: "logic", parts: e.kind === "go" ? goAnnouncement(p.name, false) : announcement(p.name, e.data.new, false) } });
      } else if (e.kind === "item") {
        items ??= { ...this.#items };
        const id = relaySlotId(e);
        items[id] = (items[id] ?? []).concat(e.data.list);
      } else if (e.kind === "hint") {
        hints ??= new Map(this.#hints);
        for (const h of e.data.list) hints.set(`${e.team}:${h.from}:${h.location}`, { ...h, team: e.team });
      } else if (e.kind === "gap") news.push({ ...e, time, data: { start: e.data.start + this.#skew, end: e.data.end + this.#skew } });
      else news.push({ ...e, time });
    }
    if (items) this.#items = items;
    if (hints) this.#hints = hints;
    if (news.length) this.history = this.history.concat(news);
    // Shown at once: while the relay announces, the app does not.
    this.#add(said);
    this.#settle();
  }

  /** Keeps the lines the app does not have itself. Lines newer than
   *  FRESH_MS wait, since the app's own copy may arrive after the relay's.
   *  Alone, there is no other copy to wait for. */
  #settle() {
    const now = this.alone ? Infinity : Date.now();
    const old = this.#fresh.filter((e) => now - e.time >= FRESH_MS);
    this.#fresh = this.#fresh.filter((e) => now - e.time < FRESH_MS);
    if (this.#fresh.length && this.#settling === undefined) {
      this.#settling = setTimeout(() => {
        this.#settling = undefined;
        this.#settle();
      }, FRESH_MS);
    }
    this.#add(old);
  }

  /** Puts lines in the feed, except those the app has itself. */
  #add(old: RelayLine[]) {
    if (!old.length) return;
    const own = new Map<string, LogEntry[]>();
    for (const e of ap.log) {
      const k = lineKey(e.kind, e.parts);
      const list = own.get(k);
      if (list) list.push(e);
      else own.set(k, [e]);
    }
    const extra = old.filter((e) => {
      const same = own.get(lineKey(e.data.kind, e.data.parts))?.find((o) => !this.#paired.has(o.id) && Math.abs(o.time - e.time) < SAME_MS);
      if (same) this.#paired.add(same.id);
      return !same;
    });
    if (extra.length) this.#lines = [...this.#lines, ...extra].sort((a, b) => a.time - b.time || a.id - b.id);
  }
}

export const relay = new RelayStore();
