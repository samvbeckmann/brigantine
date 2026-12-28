<script lang="ts">
  // A scrolling, filterable list of log entries. Stays pinned to the newest
  // message unless the user has scrolled up.
  import CopyIcon from "@lucide/svelte/icons/copy";
  import { context, copyText, type ContextItems } from "../ui/context";
  import { tick } from "svelte";
  import Skull from "@lucide/svelte/icons/skull";
  import Parts from "./Parts.svelte";
  import { partsText, type LogEntry, type Part } from "./types";
  import { relay } from "../relay/store.svelte";

  let {
    include,
    empty = "Nothing yet.",
    children,
  }: {
    include: (e: LogEntry) => boolean;
    empty?: string;
    children?: import("svelte").Snippet;
  } = $props();

  const RENDER_LIMIT = 1500;

  let filter = $state("");
  let list: HTMLDivElement | undefined = $state();
  let pinned = $state(true);

  let shown = $derived.by(() => {
    const needle = filter.trim().toLowerCase();
    const rows = relay.feed.filter((e) => include(e) && (!needle || partsText(e.parts).toLowerCase().includes(needle)));
    return rows.length > RENDER_LIMIT ? rows.slice(-RENDER_LIMIT) : rows;
  });

  // With a relay the list can reach back days, so each new day is named.
  const day = new Intl.DateTimeFormat(undefined, { weekday: "long", month: "long", day: "numeric" });
  function heading(i: number): string | null {
    const e = shown[i];
    const before = shown[i - 1];
    if (!before) return relay.link ? day.format(e.time) : null;
    return new Date(before.time).toDateString() !== new Date(e.time).toDateString() ? day.format(e.time) : null;
  }

  const fmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });

  /** A death's text starts with a "☠", in the relay's records too; the
   *  graph's skull is drawn instead. */
  function withoutSkull(parts: Part[]): Part[] {
    const [first, ...rest] = parts;
    return first?.type === "text" && first.text.startsWith("☠") ? [{ ...first, text: first.text.slice(1).trimStart() }, ...rest] : parts;
  }

  function onScroll() {
    // A hidden tab has no height; ignore it so it stays pinned to the newest.
    if (!list || list.clientHeight === 0) return;
    pinned = list.scrollHeight - list.scrollTop - list.clientHeight < 24;
  }

  $effect(() => {
    void shown.length;
    if (pinned && list) tick().then(() => list && (list.scrollTop = list.scrollHeight));
  });

  // A tab hidden behind another can't scroll, so it would open at the top.
  // When the list gets its size back (or is resized), go to the newest again.
  $effect(() => {
    if (!list) return;
    const el = list;
    const ro = new ResizeObserver(() => {
      if (pinned && el.clientHeight > 0) el.scrollTop = el.scrollHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  const copyRow: ContextItems = (row) => [
    { label: "Copy message", icon: CopyIcon, run: () => copyText(row.querySelector(".text")?.textContent?.trim() ?? "") },
  ];

  function jump() {
    pinned = true;
    if (list) list.scrollTop = list.scrollHeight;
  }
</script>

<div class="log-panel">
  <div class="toolbar">
    <input class="filter" placeholder="Filter" bind:value={filter} aria-label="Filter messages" />
  </div>
  <div class="list" bind:this={list} onscroll={onScroll} role="log" aria-live="polite">
    {#each shown as e, i (e.id)}
      {@const h = heading(i)}
      {#if h}<div class="divider">{h}</div>{/if}
      <div class="row kind-{e.kind}" use:context={copyRow}>
        <span class="time num">{fmt.format(e.time)}</span>
        <span class="text">{#if e.kind === "death_link"}<span class="skull"><Skull size={14} aria-hidden="true" /></span><Parts parts={withoutSkull(e.parts)} />{:else}<Parts parts={e.parts} />{/if}</span>
      </div>
    {:else}
      <p class="empty">{filter ? "No messages match the filter." : empty}</p>
    {/each}
  </div>
  {#if !pinned}
    <button class="jump" onclick={jump}>↓ Newest</button>
  {/if}
  {@render children?.()}
</div>

<style>
  .log-panel {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .filter {
    flex: 1;
    min-width: 0;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: var(--space-1) 0;
    font-size: var(--text-md);
    user-select: text;
  }
  .row {
    display: flex;
    gap: var(--space-3);
    padding: var(--space-0) var(--space-3);
    line-height: 1.35;
  }
  .divider {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  .divider::before,
  .divider::after {
    content: "";
    flex: 1;
    border-top: 1px solid var(--border);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .time {
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }
  .text {
    overflow-wrap: anywhere;
  }
  .kind-local .text,
  .kind-system .text {
    color: var(--text-dim);
  }
  /* Hints are in their own panel too, so here they step back. */
  .row.kind-hint {
    opacity: 0.7;
  }
  /* The app's own note: checks a pickup put in logic. Orange, which no
     player, item or location uses here, so it stands out; the name too. */
  .kind-logic .text,
  .kind-logic .text :global(*) {
    color: var(--logic-note);
  }
  .kind-death_link .text {
    color: var(--death);
  }
  .skull {
    display: inline-block;
    margin-right: var(--space-1);
    vertical-align: -0.04em;
    line-height: 1;
  }
  .kind-command .text {
    color: var(--command);
  }
  .jump {
    position: absolute;
    right: 1rem;
    bottom: 3.2rem;
    font-size: var(--text-xs);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.4);
  }
</style>
