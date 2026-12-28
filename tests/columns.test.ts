import "./browser";
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { ColumnLayout } from "../src/lib/ui/columns.svelte";

type Key = "item" | "from" | "where";
const make = (extra: { key: any; label: string; width: number }[] = []) =>
  new ColumnLayout<Key | "opens">("test", [{ key: "item", label: "Item", width: 100 }, ...extra, { key: "from", label: "From", width: 80 }, { key: "where", label: "Where", width: 60, min: 50 }]);
const keys = (l: ColumnLayout<any>) => l.visible().map((c) => c.key);

beforeEach(() => localStorage.clear());

test("remembers order, widths and what is hidden", () => {
  const a = make();
  a.move("where", -1);
  a.setWidth("where", 10);
  a.toggle("item");
  const b = make();
  assert.deepEqual(keys(b), ["where", "from"]);
  assert.equal(b.width("where"), 50);
  assert.equal(b.total(), 130);
  b.reset();
  assert.deepEqual(keys(make()), ["item", "from", "where"]);
});

test("puts a new column after the one it follows", () => {
  make().move("item", 1); // from, item, where
  assert.deepEqual(keys(make([{ key: "opens", label: "Opens", width: 70 }])), ["from", "item", "opens", "where"]);
});

test("never hides the last column", () => {
  const a = make();
  for (const k of ["item", "from", "where"] as const) a.toggle(k);
  assert.deepEqual(keys(a), ["where"]);
});

test("starts over from something unreadable", () => {
  localStorage.setItem("brigantine.columns.test", "{nope");
  assert.deepEqual(keys(make()), ["item", "from", "where"]);
});
