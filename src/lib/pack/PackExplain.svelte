<script lang="ts">
  // Why a section has its level under the pack's own rules: each rule that
  // applies (its location's, then its own), each term ticked or crossed,
  // with item counts. For script terms the backend works out how many of
  // an item the script wants, so a picto-level check reads "Picto: 3 of 116".
  import { pack } from "./store.svelte";
  import { packClient } from "./client";
  import { Level, type RuleExplain, type TermExplain } from "./types";

  let { section }: { section: number } = $props();

  let result: RuleExplain | null = $state(null);
  let error: string | null = $state(null);

  $effect(() => {
    const s = section;
    // Ask again when items or checks change.
    void pack.items;
    void pack.sections;
    let stale = false;
    packClient.explain(s).then(
      (r) => {
        if (!stale) {
          result = r;
          error = null;
        }
      },
      (e) => {
        if (!stale) error = String(e);
      },
    );
    return () => (stale = true);
  });

  function verdict(l: number): { text: string; cls: string } {
    if (l >= Level.Normal) return { text: "In logic.", cls: "ok" };
    if (l === Level.SequenceBreak) return { text: "Sequence break: reachable, but an optional requirement is missing.", cls: "break" };
    if (l === Level.Inspect) return { text: "Can be looked at, not collected.", cls: "inspect" };
    return { text: "Not in logic.", cls: "no" };
  }

  /** ✓, ✗, or △ for a missing optional term (a sequence break). */
  function mark(t: TermExplain): { sym: string; cls: string } {
    if (t.level >= Level.Normal) return { sym: "✓", cls: "ok" };
    if (t.wrap === "optional") return { sym: "△", cls: "break" };
    if (t.wrap === "inspect" && t.level > Level.None) return { sym: "✓", cls: "ok" };
    return { sym: "✗", cls: "no" };
  }

  /** An item code term shows its count only when it needs more than one. */
  function isCode(t: TermExplain): boolean {
    return t.items.length === 1 && t.items[0].name === t.text;
  }
</script>

{#snippet term(t: TermExplain)}
  {@const m = mark(t)}
  <li>
    <span class="mark {m.cls}">{m.sym}</span>
    {#if isCode(t)}
      {@const it = t.items[0]}
      <span class="name">{t.text}</span>{(it.need ?? 1) > 1 ? `: ${it.have} of ${it.need}` : ""}
    {:else}
      <span class="name">{t.text || "nothing"}</span>
    {/if}
    {#if t.wrap === "optional"}<span class="dim">(optional)</span>{/if}
    {#if t.wrap === "inspect"}<span class="dim">(to look at)</span>{/if}
    <!-- What a script looked at matters only when it fails. -->
    {#if !isCode(t) && t.level < Level.Normal}
      {#each t.items as it (it.code)}
        <div class="count">
          {it.name}: {it.need === null ? it.have : `${it.have} of ${it.need}`}
        </div>
      {/each}
    {/if}
  </li>
{/snippet}

<div class="explain">
  {#if error}
    <p class="error">{error}</p>
  {:else if !result}
    <p class="dim">Checking the pack's rules…</p>
  {:else}
    {@const v = verdict(result.level)}
    <p class={v.cls}>{v.text}</p>
    {#each result.scopes as sc, i (i)}
      <div class="block">
        <span class="label">{sc.kind === "location" ? sc.name : "This check"}</span>
        {#if sc.alts.length === 1}
          <ul>{#each sc.alts[0].terms as t, j (j)}{@render term(t)}{/each}</ul>
        {:else}
          <span class="dim">any one of:</span>
          {#each sc.alts as alt, j (j)}
            <ul class="alt" class:best={alt.level === sc.level && sc.level > Level.None}>
              {#each alt.terms as t, k (k)}{@render term(t)}{/each}
            </ul>
          {/each}
        {/if}
      </div>
    {:else}
      <p class="dim">The pack sets no rules for this check.</p>
    {/each}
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
  ul {
    margin: 0.1rem 0 0;
    padding-left: 0.2rem;
    list-style: none;
  }
  .alt {
    margin-top: 0.2rem;
    padding-left: 0.4rem;
    border-left: 2px solid transparent;
  }
  .alt.best {
    border-left-color: var(--border);
  }
  .mark {
    display: inline-block;
    width: 1em;
    font-weight: 700;
  }
  .name {
    font-weight: 600;
  }
  .count {
    margin-left: 1.2em;
    color: var(--text-dim);
  }
  .ok {
    color: var(--pin-normal);
  }
  .no {
    color: var(--pin-none);
  }
  .break {
    color: #ffff20;
  }
  .inspect {
    color: var(--pin-inspect);
  }
  .dim {
    color: var(--text-dim);
  }
  .error {
    color: var(--danger);
  }
</style>
