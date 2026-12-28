import { FakeSocket } from "./browser";
import { after, beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { ap } from "../src/lib/ap/store.svelte";
import { partsText } from "../src/lib/ap/types";
import { parseLink, relay, relaySlotId } from "../src/lib/relay/store.svelte";
import { colors } from "../src/lib/relay/colors.svelte";
import { opens, opensMark } from "../src/lib/ut/opens.svelte";

const LINK = "https://relay.test/r/3#abc123";
const player = (slot: number, name: string, more = {}) => ({ team: 0, slot, name, game: "G", checks: 0, total: 9, items: 0, deaths: 0, last_check: null, goal: false, ...more });
const ANA = relaySlotId({ team: 0, slot: 1 });

/** Joins as the relay's own page does; `more` goes over what it greets with. */
function join(more = {}) {
  relay.open(LINK);
  const s = FakeSocket.last;
  s.onopen!();
  s.says({ type: "hello", room: { id: 3, seed: "S" }, status: { state: "following" }, players: [player(1, "Ana"), player(2, "Ben")], now: Date.now(), lists: true, opens: true, colors: true, ...more });
  return s;
}
const hint = (id: number, item: string, more = {}) => ({
  id, time: Date.now(), team: 0, slot: 1, kind: "hint",
  data: { list: [{ item, flags: 1, to: 1, to_name: "Ana", from: 2, from_name: "Ben", location: 7, location_name: "Chest", entrance: "", found: false, status: 30, ...more }] },
});

beforeEach(() => {
  localStorage.clear();
  ap.slots = [];
  relay.you = null;
});

// Its timers would keep the tests from ending.
after(() => relay.open(""));

test("reads room links", () => {
  assert.deepEqual(parseLink(` ${LINK} `), { socket: "wss://relay.test/v1/rooms/3/live", token: "abc123" });
  assert.equal(parseLink("http://localhost:8799/r/1#ab")?.socket, "ws://localhost:8799/v1/rooms/1/live");
  for (const bad of ["", "https://relay.test/r/3", "ftp://relay.test/r/3#ab", "https://relay.test/r/x#ab"]) assert.equal(parseLink(bad), null);
});

test("sends the token inside the socket, and comes to life", () => {
  const s = join();
  assert.ok(!s.url.includes("abc123"));
  assert.equal(s.sent[0].token, "abc123");
  assert.equal(relay.state, "live");
  assert.ok(relay.covers);
});

test("stops at a link that is not valid any more", () => {
  const s = join();
  s.says({ type: "error", error: "no", denied: true });
  assert.equal(relay.state, "failed");
});

test("a later hint replaces the earlier one for its check", () => {
  const s = join();
  s.says({ type: "events", more: false, events: [hint(1, "Hook")] });
  s.says({ type: "events", more: false, events: [hint(2, "Hook", { found: true, status: 40 })] });
  assert.deepEqual(relay.hints.map((h) => [h.item, h.found, h.receiving]), [["Hook", true, "Ana"]]);
});

test("keeps the names of checks, which come once", () => {
  const s = join();
  relay.show("test", ANA);
  assert.deepEqual(s.sent.at(-1), { watch: [[0, 1]] });
  const list = { ok: true, names: [[7, "Chest", "Cave"], [8, "Shop", "Town"]], in: [7], breaks: [], out: [8], checked: [], hinted: [7], excluded: [], unconnected: [], goal: null };
  s.says({ type: "logic", team: 0, slot: 1, logic: list });
  s.says({ type: "logic", team: 0, slot: 1, logic: { ...list, names: [], in: [8], out: [], checked: [7] } });
  const now = relay.lists[ANA]!;
  assert.deepEqual(now.locations.map((l) => [l.name, l.region]), [["Shop", "Town"]]);
  assert.deepEqual(now.checked.map((l) => l.name), ["Chest"]);
  // Not asked for: left alone.
  s.says({ type: "logic", team: 0, slot: 2, logic: list });
  assert.ok(!(relaySlotId({ team: 0, slot: 2 }) in relay.lists));
  relay.show("test", null);
  assert.deepEqual(relay.lists, {});
});

test("matches answers to questions", async () => {
  const s = join();
  const [a, b] = [relay.explain(ANA, 7), relay.explain(ANA, 8)];
  const [x, y] = s.sent.slice(-2).map((m) => m.explain);
  assert.deepEqual([x.location, y.location], [7, 8]);
  s.says({ type: "explained", id: y.id, error: "busy" });
  s.says({ type: "explained", id: x.id, result: { name: "Chest" } });
  assert.equal((await a).name, "Chest");
  await assert.rejects(b, /busy/);
});

test("shows what a hinted item opens, by the relay", () => {
  const s = join();
  s.says({ type: "events", more: false, events: [hint(1, "Hook")] });
  s.says({ type: "opens", opens: [{ team: 0, slot: 1, items: { Hook: 3 } }] });
  const [h] = relay.hints;
  assert.equal(opens.of(h), 3);
  assert.equal(opensMark(h)?.n, 3);
  assert.equal(opens.of({ ...h, found: true }), 0);
  // The whole list each time.
  s.says({ type: "opens", opens: [] });
  assert.equal(opens.of(h), 0);
  assert.equal(opensMark(h), null);
});

test("an older relay counts nothing", () => {
  join({ opens: undefined });
  assert.ok(!relay.hasOpens);
});

test("gives each player a color, and takes picks", () => {
  const s = join();
  const [ana, ben] = [colors.of(0, 1), colors.of(0, 2)];
  assert.ok(ana !== ben);
  s.says({ type: "players", players: [player(1, "Ana", { color: "#ABD86C" }), player(2, "Ben", { color: "url(x)" })] });
  assert.equal(colors.of(0, 1), "#abd86c");
  assert.equal(colors.of(0, 2), ben);
  colors.pick(0, 2, "#f0373f");
  assert.equal(colors.of(0, 2), "#f0373f");
  assert.deepEqual(s.sent.at(-1), { color: { team: 0, slot: 2, color: "#f0373f" } });
});

test("says in the feed who enters go mode", () => {
  const s = join();
  s.says({ type: "events", more: false, events: [{ id: 1, time: Date.now(), team: 0, slot: 1, kind: "go", data: { items: [] } }] });
  assert.equal(relay.feed.at(-1)?.kind, "logic");
  assert.equal(partsText(relay.feed.at(-1)!.parts), "Ana is in go mode!");
});
