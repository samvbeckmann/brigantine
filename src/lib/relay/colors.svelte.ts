// A color per player, the same in the Tracker and the graph. Players can pick
// their own; the room's relay keeps the picks and shares them with everyone.
// Without one, or with one too old for it, a pick shows only in this app.

import { untrack } from "svelte";
import { ap } from "../ap/store.svelte";
import { relay } from "./store.svelte";

/** What players can pick from: all read well on the panels. */
export const CHOICES = [
  { color: "#f0373f", name: "Red" },
  { color: "#e76624", name: "Orange" },
  { color: "#ffb48a", name: "Peach" },
  { color: "#b39a78", name: "Tan" },
  { color: "#d28e05", name: "Gold" },
  { color: "#e8dc6a", name: "Yellow" },
  { color: "#abd86c", name: "Lime" },
  { color: "#0aac23", name: "Green" },
  { color: "#00a888", name: "Teal" },
  { color: "#3fdbe2", name: "Cyan" },
  { color: "#9cc9ff", name: "Sky" },
  { color: "#338ced", name: "Blue" },
  { color: "#9887ef", name: "Violet" },
  { color: "#c45cf0", name: "Purple" },
  { color: "#e24d8b", name: "Pink" },
  { color: "#f2b8e0", name: "Pale pink" },
];

/** Default colors, by place in the room, so hiding one never recolors the
 *  rest. Each is as unlike the ones before it as it can be; the first four
 *  also stay apart for colorblind readers, and those near Brigantine's own
 *  teal come last. */
const DEFAULTS = [
  "#338ced", // blue
  "#e76624", // orange
  "#e8dc6a", // yellow
  "#e24d8b", // pink
  "#0aac23", // green
  "#c45cf0", // purple
  "#9cc9ff", // sky
  "#d28e05", // gold
  "#9887ef", // violet
  "#abd86c", // lime
  "#f2b8e0", // pale pink
  "#f0373f", // red
  "#b39a78", // tan
  "#3fdbe2", // cyan
  "#ffb48a", // peach
  "#00a888", // teal
];
/** Players past those are gray and told apart by name. */
const OTHER = "#8b8b93";

const KEY = "brigantine.colors";
const COLOR = /^#[0-9a-f]{6}$/i;

/** A color picked here. `sent` once
 *  the relay has it; from then on the relay's word counts, as the pick can
 *  also be changed on another computer. */
type Pick = { color: string; sent: boolean };

class Colors {
  /** Picks made in this app, by room seed, then "team:slot". */
  #picks: Record<string, Record<string, Pick>> = $state({});
  #seed = $derived(ap.room?.seed ?? relay.seed);
  #mine = $derived((this.#seed && this.#picks[this.#seed]) || {});

  /** Which room it is, is known, so a pick can be kept. */
  ready = $derived(!!this.#seed);

  constructor() {
    try {
      this.#picks = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    } catch {
      // Unreadable: no picks.
    }
    $effect.root(() => {
      // On connecting to the relay: tells it the picks it does not have.
      $effect(() => {
        if (relay.state !== "live" || !relay.hasColors) return;
        untrack(() => {
          for (const [key, p] of Object.entries(this.#mine)) {
            const [team, slot] = key.split(":").map(Number);
            if (!p.sent || this.#shared(team, slot) === undefined) relay.sendColor(team, slot, p.color);
          }
        });
      });
      // It has a pick once it says so.
      $effect(() => {
        const got = Object.entries(this.#mine).filter(([key, p]) => !p.sent && relay.players.some((r) => `${r.team}:${r.slot}` === key && r.color === p.color));
        if (!got.length) return;
        untrack(() => {
          for (const [, p] of got) p.sent = true;
          this.#save();
        });
      });
    });
  }

  #save() {
    localStorage.setItem(KEY, JSON.stringify(this.#picks));
  }

  #shared(team: number, slot: number): string | undefined {
    return relay.players.find((p) => p.team === team && p.slot === slot)?.color;
  }

  /** The color picked for a player; null while it is the default. */
  private picked(team: number, slot: number): string | null {
    const mine = this.#mine[`${team}:${slot}`];
    const color = mine && !mine.sent ? mine.color : (this.#shared(team, slot) ?? mine?.color);
    return color && COLOR.test(color) ? color.toLowerCase() : null;
  }

  private byPlace(team: number, slot: number): string {
    // By the relay's list when it has one, as its own page only knows that.
    const at = (list: { team: number; slot: number }[]) => list.findIndex((p) => p.team === team && p.slot === slot);
    const place = at(relay.players);
    return DEFAULTS[place >= 0 ? place : at(ap.room?.players ?? [])] ?? OTHER;
  }

  of(team: number, slot: number): string {
    return this.picked(team, slot) ?? this.byPlace(team, slot);
  }

  /** The colors of everyone else in the room, with their names. */
  takenBy(team: number, slot: number): Record<string, string> {
    const list = ap.room?.players ?? relay.players;
    return Object.fromEntries(list.filter((p) => p.team !== team || p.slot !== slot).map((p) => [this.of(p.team, p.slot), p.name]));
  }

  /** Picks a color for one of the user's own slots. */
  pick(team: number, slot: number, color: string) {
    if (!this.#seed) return;
    (this.#picks[this.#seed] ??= {})[`${team}:${slot}`] = { color, sent: false };
    this.#save();
    relay.sendColor(team, slot, color);
  }
}

export const colors = new Colors();
