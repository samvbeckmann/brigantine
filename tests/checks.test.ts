import { test } from "node:test";
import assert from "node:assert/strict";
import { checkLevel, excludedIds, levelKind, levelStand, openChecks, utLevels, type Logic } from "../src/lib/checks";
import { hintMark, pinFill } from "../src/lib/pack/pins";
import { Highlight, Level, type PackLocationLevels } from "../src/lib/pack/types";

const loc = (id: number, more = {}) => ({ id, name: `Check ${id}`, region: "Cave", glitched: false, hinted: false, excluded: false, ...more });
const LOGIC: Logic = { locations: [loc(1), loc(2, { glitched: true })], out_of_logic: [loc(3), loc(4, { excluded: true }), loc(5)], checked: [loc(9, { excluded: true })] };
const rated = (levels: Record<number, number>): PackLocationLevels => ({
  slot: 1,
  locations: Object.entries(levels).map(([id, level]) => ({ id: Number(id), name: `Pack ${id}`, level, section: Number(id) * 10, group: "Area", hinted: false })),
});
const stand = (l: { out: boolean; glitched: boolean }) => (l.out ? "out" : l.glitched ? "break" : "in");
const standings = (list: ReturnType<typeof openChecks>) => Object.fromEntries(list.map((l) => [l.id, stand(l)]));

test("reads levels as states and standings", () => {
  const { None, Partial, Inspect, SequenceBreak, Normal, Cleared } = Level;
  const all = [None, Partial, Inspect, SequenceBreak, Normal, Cleared];
  assert.deepEqual(all.map(levelKind), ["out", "break", "inspect", "break", "in", "done"]);
  assert.deepEqual(all.map(levelStand), ["out", "break", "out", "break", "in", "in"]);
});

test("goes by Universal Tracker first, but keeps the pack's breaks", () => {
  const { None, Partial, Inspect, SequenceBreak, Normal } = Level;
  assert.equal(checkLevel(Normal, None), Normal);
  assert.equal(checkLevel(None, Normal), None);
  assert.equal(checkLevel(None, SequenceBreak), SequenceBreak);
  assert.equal(checkLevel(None, Partial), Partial);
  assert.equal(checkLevel(None, Inspect), None);
  assert.equal(checkLevel(undefined, Inspect), Inspect);
  assert.equal(checkLevel(undefined, undefined), undefined);
});

test("lists checks by Universal Tracker", () => {
  const list = openChecks(LOGIC, rated({ 1: Level.None, 3: Level.SequenceBreak, 4: Level.Normal }));
  assert.deepEqual(standings(list), { 1: "in", 2: "break", 3: "break", 4: "out", 5: "out" });
  assert.deepEqual(list.map((l) => l.section), [10, undefined, 30, 40, undefined]);
  // Without a pack for the slot.
  assert.deepEqual(standings(openChecks(LOGIC, null)), { 1: "in", 2: "break", 3: "out", 4: "out", 5: "out" });
  assert.deepEqual(openChecks(null, null), []);
});

test("lists checks by the pack's rules, with regions where known", () => {
  const pack = rated({ 1: Level.None, 2: Level.Normal, 4: Level.Inspect, 7: Level.Partial });
  const list = openChecks(LOGIC, pack, { byPack: true });
  assert.deepEqual(standings(list), { 1: "out", 2: "in", 4: "out", 7: "break" });
  assert.deepEqual(list.map((l) => l.region), ["Cave", "Cave", "Cave", "Area"]);
  assert.deepEqual(list.filter((l) => l.excluded).map((l) => l.id), [4]);
  // What the pack leaves out, when looking at differences.
  const more = openChecks(LOGIC, pack, { byPack: true, unmapped: true });
  assert.deepEqual(more.filter((l) => l.unmapped).map((l) => l.id), [3, 5]);
});

test("the map's popups and In Logic agree, whatever the levels", () => {
  const levels = [undefined, ...Object.values(Level).filter((l) => l !== Level.Cleared)];
  for (const p of levels) {
    for (const byPack of [true, false]) {
      if (byPack && p === undefined) continue;
      const pack = p === undefined ? null : rated({ 1: p, 2: p, 3: p });
      const ut = byPack ? new Map<number, number>() : utLevels(LOGIC);
      for (const l of openChecks(LOGIC, pack, { byPack })) {
        const inPopup = checkLevel(ut.get(l.id), pack?.locations.find((x) => x.id === l.id)?.level);
        assert.equal(levelStand(inPopup!), stand(l), `check ${l.id}, pack level ${p}, by pack ${byPack}`);
      }
    }
  }
});

test("knows the excluded checks, done or not", () => {
  assert.deepEqual([...excludedIds(LOGIC)], [4, 9]);
  assert.equal(excludedIds(null).size, 0);
});

test("colors pins and marks hints", () => {
  assert.equal(pinFill(1), "var(--pin-normal)");
  assert.ok(pinFill(3).startsWith("conic-gradient("));
  assert.equal(hintMark(Highlight.Avoid)?.label, "Hinted: avoid");
  assert.equal(hintMark(Highlight.None), null);
  assert.equal(hintMark(undefined), null);
});
