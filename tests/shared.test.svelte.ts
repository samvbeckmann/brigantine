import { flushSync } from "svelte";
import { test } from "node:test";
import assert from "node:assert/strict";
import { Shared } from "../src/lib/shared.svelte";

/** Lets effects and settled fetches through. */
async function settle() {
  flushSync();
  await new Promise((r) => setTimeout(r, 0));
}

test("fetches once for all its users, and only while it has any", async () => {
  let dep = $state(1);
  let loads = 0;
  const s = new Shared(() => (loads++, Promise.resolve(dep * 10)));
  await settle();
  assert.equal(loads, 0);
  const [a, b] = [s.use(), s.use()];
  await settle();
  assert.deepEqual([loads, s.value], [1, 10]);
  dep = 2;
  await settle();
  assert.deepEqual([loads, s.value], [2, 20]);
  a();
  a(); // Letting go twice counts once.
  dep = 3;
  await settle();
  assert.equal(s.value, 30);
  b();
  dep = 4;
  await settle();
  assert.deepEqual([loads, s.value], [3, 30]);
  s.use();
  await settle();
  assert.equal(s.value, 40);
});

test("drops answers that come too late, and failures", async () => {
  let dep = $state(0);
  const answers: { ok: (v: string) => void; fail: () => void }[] = [];
  const s = new Shared(() => (dep < 0 ? null : (void dep, new Promise<string>((ok, fail) => answers.push({ ok, fail: () => fail(new Error()) })))));
  s.use();
  flushSync();
  dep = 1;
  flushSync();
  answers[1].ok("new");
  answers[0].ok("old");
  await settle();
  assert.equal(s.value, "new");
  dep = 2;
  flushSync();
  answers[2].fail();
  await settle();
  assert.equal(s.value, "new");
  // Nothing to fetch.
  dep = -1;
  await settle();
  assert.equal(s.value, null);
});
