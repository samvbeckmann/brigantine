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
  cause: string | null;
}

export interface History {
  /** Steps per player, by "team:slot", oldest first. */
  steps: Map<string, Point[]>;
  deaths: Death[];
  goals: Map<string, number>;
  /** When the relay was away. Coming back, it learns every check and goal
   *  it missed, though not when; `missed` is whether there were any. */
  gaps: { start: number; end: number; missed: boolean }[];
  /** The first moment known about; null when nothing is. */
  start: number | null;
}

/** How long after a gap its missed checks can still come in, as the relay
 *  logs in to one slot after another. */
const CATCH_UP = 5 * 60_000;

export function readHistory(events: HistoryEvent[]): History {
  const h: History = { steps: new Map(), deaths: [], goals: new Map(), gaps: [], start: null };
  for (const e of events) {
    const from = e.kind === "gap" ? e.data.start : e.time;
    h.start = h.start === null ? from : Math.min(h.start, from);
    const key = `${e.team}:${e.slot}`;
    const gap = h.gaps.at(-1);
    if (gap && (e.kind === "check" || e.kind === "goal") && e.data.late && e.time <= gap.end + CATCH_UP) gap.missed = true;
    if (e.kind === "gap") h.gaps.push({ ...e.data, missed: false });
    else if (e.kind === "deathlink") {
      // A death from a name the room does not have belongs to no line.
      if (e.slot !== undefined) h.deaths.push({ t: e.time, key, cause: e.data.cause });
    } else if (e.kind === "goal") h.goals.set(key, e.time);
    else {
      const steps = h.steps.get(key);
      const n = (steps?.at(-1)?.n ?? 0) + e.data.list.length;
      if (steps) steps.push({ t: e.time, n });
      else h.steps.set(key, [{ t: e.time, n }]);
    }
  }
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

/** The count (checks done, or deaths) at a moment. */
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

/** A round top for the axis, and its gridlines. */
export function valueTicks(max: number, rows: number): number[] {
  const raw = Math.max(max, 1) / Math.max(rows, 1);
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = Math.max([1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw)!, 1);
  const whole = Math.ceil(step);
  return Array.from({ length: Math.ceil(max / whole) + 1 }, (_, i) => i * whole);
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const STEPS = [MIN, 5 * MIN, 15 * MIN, 30 * MIN, HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 2 * DAY, 7 * DAY, 14 * DAY, 28 * DAY];

/** Round local times across the range, at most `count` of them. */
export function timeTicks(from: number, to: number, count: number): { t: number; label: string }[] {
  const step = STEPS.find((s) => (to - from) / s <= Math.max(count, 1)) ?? STEPS.at(-1)!;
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
