<script lang="ts">
  // Why one location is or is not in logic, from Universal Tracker, as the
  // requirements still missing: one row per item, marked hard (can't reach
  // the check without it) or soft (only needed to be in logic). The world's
  // own words for its rule, when it has them, are folded away below.
  import { utClient } from "./client";
  import StateIcon from "../ui/StateIcon.svelte";
  import type { Explanation, Needed, RulePart } from "./types";

  let { slot, location }: { slot: number; location: number } = $props();

  let result: Explanation | null = $state(null);
  let error: string | null = $state(null);
  let loading = $state(true);

  $effect(() => {
    const [s, l] = [slot, location];
    let stale = false;
    loading = true;
    result = null;
    error = null;
    utClient.explain(s, l).then(
      (r) => {
        if (!stale) result = r;
      },
      (e) => {
        if (!stale) error = String(e);
      },
    ).finally(() => {
      if (!stale) loading = false;
    });
    return () => (stale = true);
  });

  /** One missing requirement. `hard`: needed to reach the check at all;
   *  otherwise only to have it in logic (sequence breaks get there already). */
  interface Missing {
    name: string;
    count: number;
    hard: boolean;
    from?: string | null;
    note?: boolean;
  }

  /** Different ways to meet one requirement, any one of which will do. */
  interface Choice {
    ways: Missing[][];
    /** There may be ways beyond these. */
    more: boolean;
  }

  /** Hard requirements first, each kind in the order found. */
  const hardFirst = (list: Missing[]) => [...list.filter((m) => m.hard), ...list.filter((m) => !m.hard)];

  /** What is missing: the items that would put the region in logic, then
   *  those the location's own rule needs. What every way needs is one flat
   *  list; an item wanted twice keeps the larger count, and is hard if
   *  either is. Where the ways differ, each is a choice of its own. */
  function missingOf(r: Explanation): { rows: Missing[]; choices: Choice[] } {
    const rows: Missing[] = [];
    const choices: Choice[] = [];
    const add = (m: Missing) => {
      const same = m.note ? undefined : rows.find((x) => !x.note && x.name === m.name);
      if (!same) rows.push(m);
      else {
        same.count = Math.max(same.count, m.count);
        same.hard ||= m.hard;
        same.from ??= m.from;
      }
    };
    // Each item is hard on its own: an area out of reach for want of a key
    // may also ask for gear that only its logic wants.
    const item = (n: Needed): Missing => ({ name: n.name, count: n.count, hard: n.hard > 0 });
    const addWays = (ways: Needed[][], hard: boolean, more: boolean) => {
      const shared = (n: Needed) => ways.every((w) => w.some((o) => o.name === n.name && o.count === n.count));
      for (const n of ways[0] ?? []) if (shared(n)) add(item(n));
      if (ways.length > 1) {
        choices.push({ ways: ways.map((w) => hardFirst(w.filter((n) => !shared(n)).map(item))), more });
      } else if (more && ways[0]?.length) add({ name: "There may be other ways", count: 1, hard, note: true });
    };
    // An older relay gives one set, hard or not as a whole.
    const waysOf = (ways: Explanation["region_ways"], needs: Explanation["region_needs"], hard: boolean): Needed[][] | null =>
      ways ?? (needs ? [needs.map((n) => ({ ...n, hard: hard ? n.count : 0 }))] : null);
    if (!r.region_in_logic) {
      const hard = !r.region_glitched;
      const ways = waysOf(r.region_ways, r.region_needs, hard);
      if (ways) addWays(ways, hard, r.region_more);
      else add({ name: `Nothing left in the seed puts ${r.region || "its region"} in logic`, count: 1, hard, note: true });
    }
    if (!r.rule_passes) {
      const hard = !r.rule_glitched;
      // Without a way to list, name what the rule mentions.
      const ways = waysOf(r.rule_ways, r.rule_needs, hard);
      const all = !ways;
      const items = r.rule_items.filter((it) => !it.have && (all || it.required));
      for (const it of items) add({ name: it.name, count: 1, hard, from: it.from });
      for (const rg of r.rule_regions) if (!rg.in_logic && (all || rg.required)) add({ name: `Reach ${rg.name}`, count: 1, hard: !rg.glitched, note: true });
      if (ways) addWays(ways, hard, r.rule_more);
      else if (!items.length) add({ name: "Nothing left in the seed passes its rule", count: 1, hard, note: true });
    }
    // An item already listed for good need not be repeated in a choice, and
    // a choice with a way that adds nothing is already met.
    const listed = (m: Missing) => rows.some((x) => !x.note && x.name === m.name && x.count >= m.count);
    const open = choices
      .map((c) => ({ ...c, ways: c.ways.map((w) => w.filter((m) => !listed(m))) }))
      .filter((c) => c.ways.every((w) => w.length));
    return { rows: hardFirst(rows), choices: open };
  }

  /** A rule message without the pointers to Universal Tracker's own commands,
   *  which can't be used here, and with half the indent, for narrow panels.
   *  What goes can run across parts, so it is found in the whole text. */
  function plain(list: RulePart[]): RulePart[] {
    const whole = list.map((p) => p.text ?? "").join("");
    const cut: [number, number][] = [];
    for (const m of whole.matchAll(/ *\[use `\/explain_more \d+` to explain\]/g)) cut.push([m.index, m.index + m[0].length]);
    for (const m of whole.matchAll(/\n( +)/g)) cut.push([m.index + 1, m.index + 1 + Math.floor(m[1].length / 2)]);
    let at = 0;
    return list.map((p) => {
      const start = at;
      at += p.text?.length ?? 0;
      return { ...p, text: (p.text ?? "").split("").filter((_, k) => !cut.some(([a, b]) => start + k >= a && start + k < b)).join("") };
    });
  }

  /** Archipelago's color names, as used by rule explanations. */
  const COLOR: Record<string, string> = {
    green: "var(--pin-normal)",
    salmon: "var(--pin-none)",
    red: "var(--pin-none)",
    cyan: "var(--pin-inspect)",
    yellow: "var(--pin-partial)",
  };
</script>

<!-- One missing requirement: the ban sign when the check cannot be reached
     without it, the "!" when it is only needed to be in logic. -->
{#snippet row(m: Missing)}
  <li>
    <span class="mark {m.hard ? 'no' : 'break'}"><StateIcon kind={m.hard ? "out" : "break"} /></span>
    <span class:name={!m.note}>{m.name}</span>{m.count > 1 ? `\u00a0×${m.count}` : ""}
    {#if m.from}<div class="count">from {m.from}</div>{/if}
  </li>
{/snippet}

<!-- One choice: each way as its own list, with OR between them. What every
     way needs is listed above, so a choice after other rows says it adds to
     them. -->
{#snippet choice(c: Choice, after: boolean)}
  {#if after}<p class="label plus">Plus either:</p>{/if}
  {#each c.ways as way, i (i)}
    {#if i}<div class="or">OR</div>{/if}
    <ul>{#each way as m (m.name)}{@render row(m)}{/each}</ul>
  {/each}
  {#if c.more}<p class="dim more">There may be other ways.</p>{/if}
{/snippet}

{#snippet parts(list: RulePart[])}
  <!-- No spaces between parts: the text keeps its own line breaks. -->
  {#each list as p, i (i)}{#if p.type === "color"}<span style:color={COLOR[p.color ?? ""] ?? null}>{p.text}</span>{:else if p.type === "item_name" || p.type === "location_name" || p.type === "entrance_name"}<span class="name">{p.text}</span>{:else}{p.text}{/if}{/each}
{/snippet}

<!-- The box's edge takes the verdict's color. -->
<div class="explain" style:--edge={result && !loading && !error ? (result.in_logic ? "var(--pin-normal)" : result.glitched ? "var(--pin-sequence)" : "var(--pin-none)") : null}>
  {#if loading}
    <p class="dim">Asking Universal Tracker… (this can take a few seconds)</p>
  {:else if error}
    <p class="error">{error}</p>
  {:else if result}
    {@const miss = missingOf(result)}
    <p class="verdict">
      {#if result.in_logic}
        <span class="ok">In logic.</span>
      {:else if result.glitched}
        <span class="break">Sequence break: reachable, but not in logic.</span>
      {:else}
        <span class="no">Not in logic.</span>
      {/if}
    </p>

    {#if !result.in_logic}
    <div class="block">
      <span class="label">Missing requirements:</span>
      {#if miss.rows.length}
        <!-- Hard requirements first, each kind in the order found. -->
        <ul>
          {#each miss.rows as m (m.name)}{@render row(m)}{/each}
        </ul>
      {/if}
      {#each miss.choices as c, i (i)}{@render choice(c, i > 0 || miss.rows.length > 0)}{/each}
      {#if !miss.rows.length && !miss.choices.length}
        <p class="dim">Universal Tracker cannot tell what is missing.</p>
      {/if}
      {#if !result.complete}<p class="dim">The search ran out of time: these items work, but fewer may do.</p>{/if}
    </div>
    {/if}

    {#if result.rule.length}
      <details class="block">
        <summary title="The game's own description of its logic">Full rule</summary>
        {#each result.rule as msg, i (i)}<div class="rule">{@render parts(plain(msg))}</div>{/each}
      </details>
    {/if}
  {/if}
</div>

<style>
  .explain {
    --edge: var(--border);
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3) var(--space-2);
    margin: var(--space-1) 0 var(--space-2);
    border-left: 2px solid var(--edge);
    background: var(--bg-field);
    border-radius: 0 var(--radius) var(--radius) 0;
  }
  p {
    margin: 0 0 var(--space-1);
  }
  .verdict {
    font-weight: 600;
  }
  .block {
    margin-top: var(--space-1);
  }
  .label {
    color: var(--text-dim);
    font-weight: 600;
    margin-right: var(--space-2);
  }
  summary {
    width: fit-content;
    color: var(--text-dim);
    cursor: pointer;
  }
  summary:hover {
    color: var(--text);
  }
  .rule {
    white-space: pre-wrap;
    margin: var(--space-0) 0 var(--space-0) var(--space-3);
    font-family: ui-monospace, monospace;
    font-size: var(--text-xs);
    word-break: break-word;
  }
  ul {
    margin: var(--space-0) 0 0;
    padding-left: var(--space-1);
    list-style: none;
  }
  .plus {
    margin: var(--space-2) 0 0;
  }
  .more {
    margin: var(--space-1) 0 0;
  }
  /* Between two ways: OR, with a line running on to the edge. */
  .or {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: var(--space-1) 0 var(--space-0);
    color: var(--text-dim);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .or::after {
    content: "";
    flex: 1;
    border-top: 1px solid var(--border-strong);
  }
  /* Wrapped lines hang past the mark, so the marks stay a clean column. */
  li {
    padding-left: 1.2em;
  }
  .mark {
    display: inline-block;
    width: 1.2em;
    margin-left: -1.2em;
    font-weight: 700;
  }
  .mark :global(svg) {
    vertical-align: -2px;
  }
  .count {
    color: var(--text-dim);
  }
  .name {
    font-weight: 600;
  }
  .ok {
    color: var(--pin-normal);
  }
  .no {
    color: var(--pin-none);
  }
  .break {
    color: var(--pin-sequence);
  }
  .dim {
    color: var(--text-dim);
  }
  .error {
    color: var(--danger);
  }
</style>
