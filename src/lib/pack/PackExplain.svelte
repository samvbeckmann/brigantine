<script lang="ts">
  // Why a section has its level under the pack's own rules: each rule that
  // applies (its location's, then its own), each term ticked or crossed,
  // with item counts. For script terms the backend works out how many of
  // an item the script wants, so a picto-level check reads "Picto: 3 of 116".
  import { pack } from "./store.svelte";
  import StateIcon, { type StateKind } from "../ui/StateIcon.svelte";
  /** The marks are the app's state icons, as on the rows: check, !, slash. */
  const KIND: Record<string, StateKind> = { ok: "in", break: "break", no: "out", inspect: "inspect" };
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

  const EDGE: Record<string, string> = { ok: "var(--pin-normal)", break: "var(--pin-sequence)", no: "var(--pin-none)", inspect: "var(--pin-inspect)" };
  function verdict(l: number): { text: string; cls: string } {
    if (l >= Level.Normal) return { text: "In logic.", cls: "ok" };
    if (l === Level.SequenceBreak) return { text: "Sequence break: reachable, but an optional requirement is missing.", cls: "break" };
    if (l === Level.Inspect) return { text: "Can be looked at, not collected.", cls: "inspect" };
    return { text: "Not in logic.", cls: "no" };
  }

  /** Met, not met, or a missing optional term (a sequence break). */
  function mark(t: TermExplain): { cls: string } {
    if (t.level >= Level.Normal) return { cls: "ok" };
    if (t.wrap === "optional") return { cls: "break" };
    if (t.wrap === "inspect" && t.level > Level.None) return { cls: "ok" };
    return { cls: "no" };
  }

  /** An item code term shows its count only when it needs more than one. */
  function isCode(t: TermExplain): boolean {
    return t.items.length === 1 && t.items[0].name === t.text;
  }
</script>

{#snippet term(t: TermExplain)}
  {@const m = mark(t)}
  <li>
    <span class="mark {m.cls}"><StateIcon kind={KIND[m.cls]} /></span>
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

<!-- The box's edge takes the verdict's color. -->
<div class="explain" style:--edge={result && !error ? EDGE[verdict(result.level).cls] : null}>
  {#if error}
    <p class="error">{error}</p>
  {:else if !result}
    <p class="dim">Checking the pack's rules…</p>
  {:else}
    {@const v = verdict(result.level)}
    <p class="verdict {v.cls}">{v.text}</p>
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
  ul {
    margin: var(--space-0) 0 0;
    padding-left: var(--space-1);
    list-style: none;
  }
  .alt {
    margin-top: var(--space-1);
    padding-left: var(--space-2);
    border-left: 2px solid transparent;
  }
  .alt.best {
    border-left-color: var(--border);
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
  .name {
    font-weight: 600;
  }
  .count {
    color: var(--text-dim);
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
