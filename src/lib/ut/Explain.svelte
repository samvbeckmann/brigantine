<script lang="ts">
  // Why one location is or is not in logic, from Universal Tracker: the
  // world's rule (when it can explain itself), how its region is reached,
  // and which single items would put it in logic.
  import { utClient } from "./client";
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

  /** Archipelago's colour names, as used by rule explanations. */
  const COLOR: Record<string, string> = {
    green: "var(--pin-normal)",
    salmon: "var(--pin-none)",
    red: "var(--pin-none)",
    cyan: "var(--pin-inspect)",
    yellow: "var(--pin-partial)",
  };
</script>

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

<div class="explain">
  {#if loading}
    <p class="dim">Asking Universal Tracker… (this can take a few seconds)</p>
  {:else if error}
    <p class="error">{error}</p>
  {:else if result}
    <p class="verdict">
      {#if result.in_logic}
        <span class="ok">In logic.</span>
      {:else if result.glitched}
        <span class="break">Reachable only as a sequence break.</span>
      {:else}
        <span class="no">Not in logic.</span>
      {/if}
    </p>

    {#if result.rule.length}
      <div class="block">
        <span class="label">Rule</span>
        {#each result.rule as msg, i (i)}<div class="rule">{@render parts(msg)}</div>{/each}
      </div>
    {/if}

    <div class="block">
      <span class="label">Region</span>
      <span class="name">{result.region || "?"}</span>
      {#if result.region_reachable}
        <span class="ok">reachable</span>
        {#if !result.in_logic && !result.glitched && !result.rule_passes}
          <div class="dim">The region is reachable, so the location's own rule is what fails.</div>
        {/if}
      {:else}
        <span class="no">not reachable</span>
        {#if result.blocked.length}
          <div class="sub">Blocked at:</div>
          <ul>
            {#each result.blocked.slice(0, 8) as b (b.name)}
              <li>
                <span class="name">{b.from}</span> → <span class="name">{b.to}</span>
                {#if b.name !== `${b.from} -> ${b.to}`}<span class="dim">({b.name})</span>{/if}
                {#if b.rule}<div class="rule">{@render parts(b.rule)}</div>{/if}
              </li>
            {/each}
            {#if result.blocked.length > 8}<li class="dim">and {result.blocked.length - 8} more</li>{/if}
          </ul>
        {/if}
        <div class="sub">Ways in:</div>
        <ul>
          {#each result.entrances as e (e.name)}
            <li>
              from <span class="name">{e.from || "?"}</span>
              <span class={e.from_reachable ? "ok" : "no"}>{e.from_reachable ? "(reachable)" : "(not reachable)"}</span>
              via {e.name}:
              <span class={e.passes ? "ok" : "no"}>{e.passes ? "rule passes" : "rule fails"}</span>
              {#if e.rule}<div class="rule">{@render parts(e.rule)}</div>{/if}
            </li>
          {:else}
            <li class="dim">No way in is known.</li>
          {/each}
        </ul>
      {/if}
    </div>

    {#if !result.in_logic}
      <div class="block">
        <span class="label">Unlocks</span>
        {#if result.unlocks.length}
          Any one of these would put it in logic:
          <span class="items">{#each result.unlocks as it, i (it)}{i ? ", " : ""}<span class="name">{it}</span>{/each}</span>
        {:else if result.unlocks_complete}
          <span class="dim">No single item does it (tried {result.items_tried}): it needs several items at once.</span>
        {:else}
          <span class="dim">None found before the search timed out.</span>
        {/if}
        {#if result.unlocks.length && !result.unlocks_complete}<span class="dim"> (search timed out; there may be more)</span>{/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .explain {
    font-size: 0.8rem;
    padding: 0.3rem 0.5rem 0.4rem;
    margin: 0.15rem 0 0.3rem;
    border-left: 2px solid var(--border);
    background: var(--bg-bar);
    border-radius: 0 4px 4px 0;
  }
  p {
    margin: 0 0 0.25rem;
  }
  .block {
    margin-top: 0.25rem;
  }
  .label {
    color: var(--text-dim);
    font-weight: 600;
    margin-right: 0.3rem;
  }
  .rule {
    margin: 0.1rem 0 0.1rem 0.6rem;
    font-family: ui-monospace, monospace;
    font-size: 0.75rem;
    word-break: break-word;
  }
  .sub {
    margin-top: 0.2rem;
    color: var(--text-dim);
  }
  ul {
    margin: 0.15rem 0 0;
    padding-left: 1.1rem;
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
