// The room's Brigantine Relay (crates/brigantine-relay): an always-on
// tracker that records the room's history. Its link is pasted in Options and
// remembered per seed. Over one live socket it gives the feed from before
// this app connected and every player's counts, so the app needs no tracker
// logins to other players' slots.

import { ap } from "../ap/store.svelte";
import { partsText, type LogEntry, type MessageKind, type Part } from "../ap/types";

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
}

export interface RelayStatus {
  state: "connecting" | "following" | "sleeping" | "reconnecting" | "archived";
  error?: string;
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
  /** The relay was away, in milliseconds. */
  | { kind: "gap"; data: { start: number; end: number } }
);

type RelayEvent = RelayLine | HistoryEvent;

type FromRelay =
  | { type: "hello"; room: { id: number; seed: string }; status: RelayStatus; players: RelayPlayer[]; now: number }
  | { type: "events"; events: RelayEvent[]; more: boolean }
  | { type: "players"; players: RelayPlayer[] }
  | { type: "status"; status: RelayStatus }
  | { type: "error"; error: string; denied: boolean };

/** A feed line; `past` ones come from the relay, not this app's connection. */
export type FeedEntry = LogEntry & { past?: boolean };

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

  /** Lines only the relay has, oldest first. */
  #lines: RelayLine[] = $state.raw([]);

  /** Every check, deathlink, goal and gap so far, in order. */
  history: HistoryEvent[] = $state.raw([]);

  /** The app's own log with the relay's lines put in by time. */
  feed: FeedEntry[] = $derived.by(() => {
    if (!this.#lines.length) return ap.log;
    const mine = new Set(ap.room?.players.filter((p) => p.me).map((p) => p.name));
    const past = this.#lines.map((e): FeedEntry => {
      const parts = e.data.parts.map((p) => (p.type === "player" ? { ...p, me: mine.has(p.text) } : p));
      const personal = (e.data.kind === "item" || e.data.kind === "hint" || e.data.kind === "death_link") && parts.some((p) => p.type === "player" && p.me);
      // Far below the app's own ids, which are small in either direction.
      return { id: -1e9 - e.id, time: e.time, kind: e.data.kind, parts, personal, slot: 0, past: true };
    });
    const out: FeedEntry[] = [];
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

  /** Switches to the seed now connected (null when none is). */
  follow(seed: string | null) {
    if (seed === this.#seed) return;
    this.#seed = seed;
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
    this.players = [];
    this.status = null;
    this.error = null;
    this.state = "off";
    if (this.#seed && this.link) {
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
    s.onopen = () => s.send(JSON.stringify({ token: link.token, since: this.#cursor, tail: BACKLOG, kinds: ["message", "check", "deathlink", "goal", "gap"] }));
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
    this.#close();
    this.state = "failed";
    this.error = error;
  }

  #receive(m: FromRelay) {
    switch (m.type) {
      case "hello":
        if (m.room.seed !== this.#seed) return this.#stop("That link is for a different room.");
        this.#failures = 0;
        this.#skew = Date.now() - m.now;
        this.status = m.status;
        this.players = m.players;
        this.error = null;
        this.state = "live";
        break;
      case "players":
        this.players = m.players;
        break;
      case "status":
        this.status = m.status;
        break;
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
    for (const e of events) {
      const time = e.time + this.#skew;
      if (e.kind === "message") this.#fresh.push({ ...e, time });
      else if (e.kind === "gap") news.push({ ...e, time, data: { start: e.data.start + this.#skew, end: e.data.end + this.#skew } });
      else news.push({ ...e, time });
    }
    if (news.length) this.history = this.history.concat(news);
    this.#settle();
  }

  /** Keeps the lines the app does not have itself. Lines newer than
   *  FRESH_MS wait, since the app's own copy may arrive after the relay's. */
  #settle() {
    const now = Date.now();
    const old = this.#fresh.filter((e) => now - e.time >= FRESH_MS);
    this.#fresh = this.#fresh.filter((e) => now - e.time < FRESH_MS);
    if (this.#fresh.length && this.#settling === undefined) {
      this.#settling = setTimeout(() => {
        this.#settling = undefined;
        this.#settle();
      }, FRESH_MS);
    }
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
