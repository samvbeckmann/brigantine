import { test } from "node:test";
import assert from "node:assert/strict";
import { at, deathSteps, duration, peak, quietCuts, readHistory, remainingSteps, stack, timeScale, timeTicks, valueTicks } from "../src/lib/relay/graph";
import type { HistoryEvent } from "../src/lib/relay/store.svelte";

const MIN = 60_000;
const HOUR = 60 * MIN;
let id = 0;
const check = (time: number, slot: number, n: number, late = false) =>
  ({ id: ++id, time, team: 0, slot, kind: "check", data: { late, list: Array.from({ length: n }, (_, i) => ({ id: i, name: "" })) } }) as HistoryEvent;
const logic = (time: number, in_logic?: number) => ({ id: ++id, time, team: 0, slot: 1, kind: "logic", data: { in_logic } }) as HistoryEvent;
const death = (time: number, slot?: number) => ({ id: ++id, time, team: 0, slot, kind: "deathlink", data: { source: null, cause: null } }) as HistoryEvent;
const gap = (start: number, end: number) => ({ id: ++id, time: end, kind: "gap", data: { start, end } }) as HistoryEvent;

test("adds up checks per player", () => {
  const h = readHistory([check(10, 1, 3), check(20, 2, 1), check(30, 1, 2)]);
  assert.deepEqual(h.steps.get("0:1"), [{ t: 10, n: 3 }, { t: 30, n: 5 }]);
  assert.deepEqual(h.steps.get("0:2"), [{ t: 20, n: 1 }]);
  assert.equal(h.start, 10);
  assert.deepEqual(h.active, [10, 20, 30]);
});

test("takes in-logic counts only once they settle", () => {
  const h = readHistory([logic(0, 50), logic(1000, 12), logic(9000), logic(10_000, 14)]);
  assert.deepEqual(h.logic.get("0:1"), [{ t: 0, n: 12 }, { t: 10_000, n: 14 }]);
  assert.deepEqual(h.active, []);
});

test("marks gaps that checks were missed in", () => {
  const h = readHistory([gap(0, HOUR), check(HOUR + MIN, 1, 4, true), gap(2 * HOUR, 3 * HOUR), check(4 * HOUR, 1, 1, true)]);
  assert.deepEqual(h.gaps.map((g) => g.missed), [true, false]);
});

test("counts deaths of players the room has", () => {
  const h = readHistory([check(5, 1, 1), death(10, 1), death(20), death(30, 1)]);
  assert.deepEqual([...deathSteps(h)], [["0:1", [{ t: 5, n: 0 }, { t: 10, n: 1 }, { t: 30, n: 2 }]]]);
});

test("counts down what remains", () => {
  const h = readHistory([check(10, 1, 3), check(20, 1, 9)]);
  const left = remainingSteps(h, [{ key: "0:1", total: 10 }, { key: "0:2", total: 5 }, { key: "0:3", total: null }]);
  assert.deepEqual(left.get("0:1"), [{ t: 10, n: 10 }, { t: 10, n: 7 }, { t: 20, n: 0 }]);
  assert.deepEqual(left.get("0:2"), [{ t: 10, n: 5 }]);
  assert.ok(!left.has("0:3"));
});

test("stacks steps on each other", () => {
  const [a, b] = stack([[{ t: 0, n: 10 }, { t: 20, n: 5 }], [{ t: 0, n: 3 }, { t: 10, n: 1 }]]);
  assert.deepEqual(a, [{ t: 0, n: 10 }, { t: 20, n: 5 }]);
  assert.deepEqual(b, [{ t: 0, n: 13 }, { t: 10, n: 11 }, { t: 20, n: 6 }]);
});

test("reads a count at a moment, and the highest from one", () => {
  const steps = [{ t: 10, n: 4 }, { t: 20, n: 9 }, { t: 30, n: 2 }];
  assert.deepEqual([5, 10, 19, 99].map((t) => at(steps, t)), [0, 4, 4, 2]);
  assert.deepEqual([0, 25, 40].map((t) => peak(steps, t)), [9, 9, 2]);
});

test("cuts out long quiet stretches", () => {
  assert.deepEqual(quietCuts([], 0, 9 * HOUR), []);
  assert.deepEqual(quietCuts([0, HOUR], 0, 2 * HOUR), []);
  assert.deepEqual(quietCuts([0, 5 * HOUR], 0, 5 * HOUR), [
    { start: 5 * MIN, end: 5 * HOUR - 5 * MIN, quiet: { start: 0, end: 5 * HOUR } },
  ]);
});

test("maps time to pixels and back around a cut", () => {
  const cuts = quietCuts([0, 5 * HOUR, 6 * HOUR], 0, 6 * HOUR);
  const s = timeScale(0, 6 * HOUR, cuts, 600, 20);
  assert.equal(s.kept, 70 * MIN);
  assert.equal(s.x(0), 0);
  assert.equal(Math.round(s.x(6 * HOUR)), 600);
  assert.equal(Math.round(s.x(cuts[0].end) - s.x(cuts[0].start)), 20);
  for (const t of [MIN, 5.5 * HOUR]) assert.ok(Math.abs(s.t(s.x(t)) - t) < 1);
});

test("picks round numbers and times for the axes", () => {
  assert.deepEqual(valueTicks(95, 4), [0, 25, 50, 75, 100]);
  assert.deepEqual(valueTicks(0, 4), [0]);
  const from = new Date(2026, 0, 5, 9, 20).getTime();
  const ticks = timeTicks(from, from + 6 * HOUR, 6);
  assert.ok(ticks.length > 0 && ticks.length <= 7);
  assert.ok(ticks.every((t) => new Date(t.t).getMinutes() === 0));
});

test("says how long in two units at most", () => {
  assert.deepEqual([16 * HOUR + 5 * MIN, 3 * HOUR, 26 * HOUR, 48 * HOUR].map(duration), ["16h 5min", "3h", "1d 2h", "2d"]);
});
