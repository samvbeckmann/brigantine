<script lang="ts">
  // One check in a list: its logic state, marks and name, with a skip button
  // on the right. In Logic and the map's popups both use it, so they match.
  // `children` go under the row, and can indent to the name with --indent.
  import type { Snippet } from "svelte";
  import HintIcon from "@lucide/svelte/icons/message-circle-question-mark";
  import ExcludedIcon from "@lucide/svelte/icons/package-x";
  import SkipIcon from "@lucide/svelte/icons/circle-chevron-right";
  import UndoIcon from "@lucide/svelte/icons/undo-2";
  import CopyIcon from "@lucide/svelte/icons/copy";
  import DetailsIcon from "@lucide/svelte/icons/info";
  import { context, copyText, type ContextItem } from "./context";
  import { itemClass, itemKind } from "../ap/types";
  import StateIcon, { STATE_LABEL, type StateKind } from "./StateIcon.svelte";

  let {
    kind,
    name,
    hint = null,
    itemFlags,
    opens = null,
    excluded = false,
    note = "",
    sub = false,
    open = false,
    ontoggle,
    skipped = false,
    onskip,
    children,
  }: {
    kind: StateKind;
    name: string;
    /** The hint mark's color and tooltip, when the check is hinted. */
    hint?: { color: string; label: string } | null;
    /** The hinted item's classification, shown on the hint mark. */
    itemFlags?: number;
    /** How many checks the hinted item would put in logic, and in words. */
    opens?: { n: number; label: string } | null;
    excluded?: boolean;
    /** Dim text after the name, like "2/3 left". */
    note?: string;
    /** Indented under the row above. */
    sub?: boolean;
    open?: boolean;
    /** Opens or closes the row's details; without it the row isn't clickable. */
    ontoggle?: () => void;
    skipped?: boolean;
    /** Skips or unskips the check; without it there is no skip button. */
    onskip?: () => void;
    children?: Snippet;
  } = $props();

  function actions(): ContextItem[] {
    return [
      ...(ontoggle ? [{ label: open ? "Hide details" : "Show details", icon: DetailsIcon, run: ontoggle }] : []),
      ...(onskip ? [{ label: skipped ? "Unskip this check" : "Skip this check", icon: skipped ? UndoIcon : SkipIcon, run: onskip }] : []),
      { label: "Copy name", icon: CopyIcon, run: () => copyText(name) },
    ];
  }
</script>

{#snippet label()}
  <span class="stand" title={STATE_LABEL[kind]}><StateIcon {kind} /></span>
  {#if excluded}<span class="excl-mark" title="Excluded: will not hold progression"><ExcludedIcon size={13} /></span>{/if}
  {#if hint && itemFlags !== undefined}
    <!-- In the item type's color; the tooltip names it. -->
    <span class="hint-mark {itemClass(itemFlags)}" title="{hint.label} ({itemKind(itemFlags).toLowerCase()} item)"><HintIcon size={13} /></span>
  {:else if hint}<span class="hint-mark" style:color={hint.color} title={hint.label}><HintIcon size={13} /></span>{/if}
  {#if hint && opens}<span class="opens" title={opens.label}>+{opens.n}</span>{/if}
  <span class="name">{name}</span>
  {#if note}<span class="note">{note}</span>{/if}
{/snippet}

<div class="check {kind}" class:sub use:context={actions}>
  {#if onskip}
    <!-- Skip, or unskip: on the row's right, shown on hover. -->
    <button
      class="skip-btn"
      title={skipped ? "Unskip: back to its logic state" : "Skip this check"}
      aria-label={skipped ? `Unskip ${name}` : `Skip ${name}`}
      onclick={onskip}
    >{#if skipped}<UndoIcon size={14} aria-hidden="true" />{:else}<SkipIcon size={14} aria-hidden="true" />{/if}</button>
  {/if}
  {#if ontoggle}
    <button class="loc" aria-expanded={open} onclick={ontoggle}>{@render label()}</button>
  {:else}
    <div class="loc static">{@render label()}</div>
  {/if}
  {@render children?.()}
</div>

<style>
  .check {
    --dot: var(--pin-normal);
    /* Past the area header's fold arrow; a list without one sets --row-start. */
    --start: var(--row-start, 1.4rem);
    /* Where the name starts, past the state icon. */
    --indent: calc(var(--start) + 13px + var(--space-2));
    position: relative;
    /* The skip button stays in its row's layer, under a list's sticky headers. */
    isolation: isolate;
  }
  .check.sub {
    --start: calc(var(--row-start, 1.4rem) + 13px + var(--space-2));
  }
  /* State icons in the map's colors. */
  .check.break {
    --dot: var(--pin-sequence);
  }
  .check.out {
    --dot: var(--pin-none);
  }
  .check.inspect {
    --dot: var(--pin-inspect);
  }
  /* Checked is gray and struck through; skipped is gray with its own mark. */
  .check.done,
  .check.skipped {
    --dot: var(--pin-cleared);
  }
  .done > .loc,
  .skipped > .loc {
    color: var(--text-dim);
  }
  .done > .loc .name {
    text-decoration: line-through;
  }
  /* The whole row is the button, edge to edge. */
  .loc {
    display: flex;
    align-items: flex-start;
    width: 100%;
    /* Static rows are divs: count the padding in the width, as buttons do. */
    box-sizing: border-box;
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    border-radius: 0;
    padding: var(--space-1) var(--space-3) var(--space-1) var(--start);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--motion-fast) ease-out;
  }
  /* Every row lights under the pointer (its skip button is there too);
     fading like the app's other hovers. */
  .loc:hover,
  .check:hover > .loc,
  .loc[aria-expanded="true"] {
    background: var(--bg-hover);
  }
  /* Nothing to open: plain text, not a button. */
  .loc.static {
    cursor: default;
  }
  .stand,
  .excl-mark,
  .hint-mark {
    /* In the middle of the first line, however many the name takes. */
    display: inline-flex;
    align-items: center;
    height: 1lh;
    flex: none;
    margin-right: var(--space-1);
  }
  .stand {
    color: var(--dot);
    margin-right: var(--space-2);
  }
  .excl-mark {
    color: var(--excluded);
  }
  .opens {
    align-self: baseline;
    flex: none;
    margin-right: var(--space-2);
    font-variant-numeric: tabular-nums;
    color: var(--pin-normal);
  }
  .name {
    align-self: baseline;
    min-width: 0;
  }
  .note {
    align-self: baseline;
    flex: none;
    margin-left: auto;
    padding-left: var(--space-3);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  /* As tall as the row's first line (with the row's padding), with its icon
     in the middle. */
  .skip-btn {
    position: absolute;
    top: 0;
    right: var(--space-2);
    z-index: 1;
    box-sizing: border-box;
    height: calc(1lh + 2 * var(--space-1));
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 4px;
    color: var(--text-dim);
    background: var(--bg-hover);
    border-color: transparent;
    opacity: 0;
    transition:
      opacity var(--motion-fast) ease-out,
      color var(--motion-fast) ease-out,
      border-color var(--motion-fast) ease-out;
  }
  .check:hover > .skip-btn,
  .skip-btn:focus-visible {
    opacity: 1;
  }
  .skip-btn:hover {
    color: var(--text);
    border-color: var(--border);
  }
  /* Without a pointer to hover with, it always shows, in room of its own. */
  @media (hover: none) {
    .skip-btn {
      opacity: 1;
      background: none;
    }
    .skip-btn + .loc {
      padding-right: 2.4rem;
    }
  }
</style>
