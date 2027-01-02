import { test } from "node:test";
import assert from "node:assert/strict";
import { roomProgress } from "../src/lib/party";

const p = (slot: number, status: number | null) => ({ team: 0, slot, status });
const r = (slot: number, goal: boolean) => ({ team: 0, slot, goal });

test("a room is done once everyone has reached their goal", () => {
  assert.equal(roomProgress([p(1, 30), p(2, 30)], []), "done");
  assert.equal(roomProgress([p(1, 30), p(2, 20)], []), "open");
  assert.equal(roomProgress([p(1, 30), p(2, 0)], []), "open");
});

test("the relay's word that someone finished counts too", () => {
  assert.equal(roomProgress([p(1, 30), p(2, 20)], [r(1, false), r(2, true)]), "done");
  assert.equal(roomProgress([p(1, 30), p(2, null)], [r(2, true)]), "done");
});

test("a room is neither while the server has not said", () => {
  assert.equal(roomProgress([], []), null);
  assert.equal(roomProgress([p(1, null), p(2, null)], []), null);
  assert.equal(roomProgress([p(1, 30), p(2, null)], [r(2, false)]), null);
});
