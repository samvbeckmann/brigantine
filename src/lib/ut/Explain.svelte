<script lang="ts">
  // Why one location is or is not in logic, from Universal Tracker, as the
  // requirements still missing: one row per item, marked hard (can't reach
  // the check without it) or soft (only needed to be in logic). The world's
  // own words for its rule follow when it has them.
  import { utClient } from "./client";
  import StateIcon from "../ui/StateIcon.svelte";
  import type { Explanation, RulePart } from "./types";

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

  /** What is missing, as one flat list: the items that would put the
   *  region in logic, then those the location's own rule names. An item
   *  wanted by both keeps the larger count, and is hard if either is. */
  function missingOf(r: Explanation): { rows: Missing[]; anyOf: Missing[] } {
    const rows: Missing[] = [];
    const add = (m: Missing) => {
      const same = m.note ? undefined : rows.find((x) => !x.note && x.name === m.name);
      if (!same) rows.push(m);
      else {
        same.count = Math.max(same.count, m.count);
        same.hard ||= m.hard;
        same.from ??= m.from;
      }
    };
    if (!r.region_in_logic) {
      const hard = !r.region_glitched;
      if (r.region_needs) for (const n of r.region_needs) add({ name: n.name, count: n.count, hard });
      else add({ name: `Nothing left in the seed puts ${r.region || "its region"} in logic`, count: 1, hard, note: true });
    }
    const ruleHard = !r.rule_glitched;
    const items = r.rule_items.filter((it) => !it.have);
    const alone = items.filter((it) => it.alone);
    // Several items that would each pass the rule alone: any one will do.
    const grouped = alone.length > 1 ? alone : [];
    for (const it of items) if (!grouped.includes(it)) add({ name: it.name, count: 1, hard: ruleHard, from: it.from });
    for (const rg of r.rule_regions) if (!rg.in_logic) add({ name: `Reach ${rg.name}`, count: 1, hard: !rg.glitched, note: true });
    if (!r.rule_passes && !items.length) {
      if (r.rule_needs) for (const n of r.rule_needs) add({ name: n.name, count: n.count, hard: ruleHard });
      else add({ name: "Nothing left in the seed passes its rule", count: 1, hard: ruleHard, note: true });
    }
    // Hard requirements first, each kind in the order found.
    const sorted = [...rows.filter((m) => m.hard), ...rows.filter((m) => !m.hard)];
    return { rows: sorted, anyOf: grouped.map((it) => ({ name: it.name, count: 1, hard: ruleHard, from: it.from })) };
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

{#snippet group(list: Missing[])}
  <li class="group">
    <span class="dim">Any one of:</span>
    <ul>{#each list as m (m.name)}{@render row(m)}{/each}</ul>
  </li>
{/snippet}

{#snippet parts(list: RulePart[])}
  {#each list as p, i (i)}
    {#if p.type === "color"}
      <span style:color={COLOR[p.color ?? ""] ?? null}>{p.text}</span>
    {:else if p.type === "item_name" || p.type === "location_name" || p.type === "entrance_name"}
      <span class="name">{p.text}</span>
    {:else}
      {p.text}
    {/if}
  {/each}
{/snippet}

<!-- The box's edge takes the verdict's color. -->
<div class="explain" style:--edge={result && !loading && !error ? (result.in_logic ? "var(--pin-normal)" : result.glitched ? "var(--pin-sequence)" : "var(--pin-none)") : null}>
  {#if loading}
    <p class="dim">Asking Universal Tracker… (this can take a few seconds)</p>
  {:else if error}
    <p class="error">{error}</p>
  {:else if result}
    {@const miss = missingOf(result)}
    <!-- An "any one of" group sits with the hard or the soft rows, as it is. -->
    {@const groupHard = miss.anyOf[0]?.hard ?? false}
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
      <span class="label">Missing requirements</span>
      <ul>
        {#each miss.rows.filter((m) => m.hard) as m (m.name)}{@render row(m)}{/each}
        {#if miss.anyOf.length && groupHard}{@render group(miss.anyOf)}{/if}
        {#each miss.rows.filter((m) => !m.hard) as m (m.name)}{@render row(m)}{/each}
        {#if miss.anyOf.length && !groupHard}{@render group(miss.anyOf)}{/if}
        {#if !miss.rows.length && !miss.anyOf.length}
          <li class="dim">Universal Tracker cannot tell what is missing.</li>
        {/if}
      </ul>
      {#if !result.complete}<p class="dim">The search ran out of time: these items work, but fewer may do.</p>{/if}
    </div>
    {/if}

    {#if result.rule.length}
      <div class="block">
        <span class="label">Rule</span>
        {#each result.rule as msg, i (i)}<div class="rule">{@render parts(msg)}</div>{/each}
      </div>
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
  .rule {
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
  /* "Any one of" items sit under their heading. */
  .group ul {
    padding-left: var(--space-3);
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
