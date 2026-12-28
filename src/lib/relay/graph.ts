// The graph's data and scales, apart from drawing it.

import type { HistoryEvent } from "./store.svelte";

export interface Point {
  t: number;
  /** The count from this moment on. */
  n: number;
}

export interface Death {
  t: number;
  key: string;
}

export interface History {
  /** Steps per player, by "team:slot", oldest first. */
  steps: Map<string, Point[]>;
  /** Checks in logic per player, as steps up and down. */
  logic: Map<string, Point[]>;
  deaths: Death[];
  goals: Map<string, number>;
  /** When the relay was away. Coming back, it learns every check and goal
   *  it missed, though not when; `missed` is whether there were any. */
  gaps: { start: number; end: number; missed: boolean }[];
  /** The first moment known about; null when nothing is. */
  start: number | null;
  /** When anything happened: a check, a goal or a death. Oldest first. */
  active: number[];
}

/** How long after a gap its missed checks can still come in, as the relay
 *  logs in to one slot after another. */
const CATCH_UP = 5 * 60_000;

/** An in-logic count replaced sooner than this was never right: logging in
 *  to a slot, the relay counts once before the slot's items have come. */
const SETTLED = 2000;

export function readHistory(events: HistoryEvent[]): History {
  const h: History = { steps: new Map(), logic: new Map(), deaths: [], goals: new Map(), gaps: [], start: null, active: [] };
  for (const e of events) {
    if (e.kind === "logic") {
      // Only follows from the rest, so it does not count as something
      // happening. The last known count stands while there is none.
      if (e.data.in_logic === undefined) continue;
      const key = `${e.team}:${e.slot}`;
      const n = e.data.in_logic;
      const steps = h.logic.get(key);
      const last = steps?.at(-1);
      if (last && e.time - last.t < SETTLED) last.n = n;
      else if (steps) steps.push({ t: e.time, n });
      else h.logic.set(key, [{ t: e.time, n }]);
      continue;
    }
    const from = e.kind === "gap" ? e.data.start : e.time;
    h.start = h.start === null ? from : Math.min(h.start, from);
    const key = `${e.team}:${e.slot}`;
    const gap = h.gaps.at(-1);
    if (gap && (e.kind === "check" || e.kind === "goal") && e.data.late && e.time <= gap.end + CATCH_UP) gap.missed = true;
    if (e.kind !== "gap") h.active.push(e.time);
    if (e.kind === "gap") h.gaps.push({ ...e.data, missed: false });
    else if (e.kind === "deathlink") {
      // A death from a name the room does not have belongs to no line.
      if (e.slot !== undefined) h.deaths.push({ t: e.time, key });
    } else if (e.kind === "goal") h.goals.set(key, e.time);
    else {
      const steps = h.steps.get(key);
      const n = (steps?.at(-1)?.n ?? 0) + e.data.list.length;
      if (steps) steps.push({ t: e.time, n });
      else h.steps.set(key, [{ t: e.time, n }]);
    }
  }
  h.active.sort((a, b) => a - b);
  return h;
}

/** Deaths so far, as steps like the checks': one line per player who has
 *  died, from zero at the start of what is known. */
export function deathSteps(h: History): Map<string, Point[]> {
  const m = new Map<string, Point[]>();
  for (const d of h.deaths) {
    const steps = m.get(d.key) ?? [{ t: h.start ?? d.t, n: 0 }];
    steps.push({ t: d.t, n: steps.at(-1)!.n + 1 });
    m.set(d.key, steps);
  }
  return m;
}

/** Checks still to do, as steps down from all of a player's. Players whose
 *  total is not known are left out. */
export function remainingSteps(h: History, players: { key: string; total: number | null }[]): Map<string, Point[]> {
  const m = new Map<string, Point[]>();
  if (h.start === null) return m;
  for (const { key, total } of players) {
    if (!total) continue;
    const done = h.steps.get(key) ?? [];
    m.set(key, [{ t: h.start, n: total }, ...done.map((s) => ({ t: s.t, n: Math.max(total - s.n, 0) }))]);
  }
  return m;
}

/** Each list of steps on top of the ones before it. */
export function stack(lists: Point[][]): Point[][] {
  let below: Point[] = [];
  return lists.map((steps) => {
    const times = [...new Set([...below, ...steps].map((s) => s.t))].sort((a, b) => a - b);
    let [b, s] = [0, 0];
    below = times.map((t) => {
      while (b < below.length && below[b].t <= t) b++;
      while (s < steps.length && steps[s].t <= t) s++;
      return { t, n: (below[b - 1]?.n ?? 0) + (steps[s - 1]?.n ?? 0) };
    });
    return below;
  });
}

/** The count (checks done, left or in logic, or deaths) at a moment. */
export function at(steps: Point[], t: number): number {
  let lo = 0;
  let hi = steps.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (steps[mid].t <= t) lo = mid + 1;
    else hi = mid;
  }
  return lo ? steps[lo - 1].n : 0;
}

/** The highest count from a moment on. */
export function peak(steps: Point[], from: number): number {
  return steps.reduce((most, s) => (s.t > from ? Math.max(most, s.n) : most), at(steps, from));
}

/** A round top for the axis, and its gridlines. */
export function valueTicks(max: number, rows: number): number[] {
  const raw = Math.max(max, 1) / Math.max(rows, 1);
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = Math.max([1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw)!, 1);
  const whole = Math.ceil(step);
  return Array.from({ length: Math.ceil(max / whole) + 1 }, (_, i) => i * whole);
}

/** A stretch of time left out of the graph. */
export interface Cut {
  start: number;
  end: number;
  /** The whole quiet stretch, with the bit kept at each end. */
  quiet: { start: number; end: number };
}

/** How long nothing must happen for the stretch to be cut out. */
const QUIET = 2 * 60 * 60_000;
/** What is kept of a quiet stretch at each end, so the last check before
 *  it and the first after do not touch the cut. */
const KEEP = 5 * 60_000;

/** The quiet stretches in a range. None when all of it is quiet, as there
 *  would be nothing left to show. */
export function quietCuts(active: number[], from: number, to: number): Cut[] {
  const inside = active.filter((t) => t >= from && t <= to);
  if (!inside.length) return [];
  const edges = [from, ...inside, to];
  const out: Cut[] = [];
  for (let i = 1; i < edges.length; i++) {
    const quiet = { start: edges[i - 1], end: edges[i] };
    if (quiet.end - quiet.start >= QUIET) out.push({ start: quiet.start + KEEP, end: quiet.end - KEEP, quiet });
  }
  return out;
}

/** Time to pixels and back over a width, each cut taking `cutWidth`. */
export function timeScale(from: number, to: number, cuts: Cut[], width: number, cutWidth: number) {
  const gap = cuts.length ? Math.min(cutWidth, width / (3 * cuts.length)) : 0;
  const kept = to - from - cuts.reduce((n, c) => n + c.end - c.start, 0);
  const perMs = (width - gap * cuts.length) / kept;
  // Kept and cut stretches in turn, each with where it starts and its width.
  const parts: { start: number; end: number; x: number; w: number }[] = [];
  let t = from;
  let x = 0;
  const add = (end: number, w: number) => {
    parts.push({ start: t, end, x, w });
    t = end;
    x += w;
  };
  for (const c of cuts) {
    add(c.start, (c.start - t) * perMs);
    add(c.end, gap);
  }
  add(to, (to - t) * perMs);
  return {
    /** How much time is drawn. */
    kept,
    x(at: number): number {
      const p = parts.find((p) => at <= p.end) ?? parts.at(-1)!;
      return p.x + ((at - p.start) / (p.end - p.start || 1)) * p.w;
    },
    t(px: number): number {
      const p = parts.find((p) => px <= p.x + p.w) ?? parts.at(-1)!;
      return p.start + ((px - p.x) / (p.w || 1)) * (p.end - p.start);
    },
  };
}

/** A length of time, in its two largest units at most. */
export function duration(ms: number): string {
  const m = Math.round(ms / 60_000);
  const [d, h] = [Math.floor(m / 1440), Math.floor((m % 1440) / 60)];
  if (d) return h ? `${d}d ${h}h` : `${d}d`;
  return m % 60 ? `${h}h ${m % 60}min` : `${h}h`;
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const STEPS = [MIN, 5 * MIN, 15 * MIN, 30 * MIN, HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 2 * DAY, 7 * DAY, 14 * DAY, 28 * DAY];

/** Round local times across the range, at most `count` of them in every
 *  `span` of it. */
export function timeTicks(from: number, to: number, count: number, span = to - from): { t: number; label: string }[] {
  const step = STEPS.find((s) => span / s <= Math.max(count, 1)) ?? STEPS.at(-1)!;
  const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
  const date = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
  const out: { t: number; label: string }[] = [];
  // From local midnight, so labels fall on round hours. Days are counted on
  // the calendar, since one with a clock change is not 24 hours long.
  const d = new Date(from);
  d.setHours(0, 0, 0, 0);
  while (d.getTime() <= to) {
    const midnight = d.getTime();
    const next = new Date(d);
    next.setDate(d.getDate() + Math.max(step / DAY, 1));
    for (let t = midnight; t < next.getTime() && t <= to; t += step) {
      if (t >= from) out.push({ t, label: t === midnight ? date.format(t) : clock.format(t) });
      if (step >= DAY) break;
    }
    d.setTime(next.getTime());
  }
  return out;
}
