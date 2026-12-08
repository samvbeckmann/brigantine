<script lang="ts">
  // A scrolling, filterable list of log entries. Stays pinned to the newest
  // message unless the user has scrolled up.
  import { tick } from "svelte";
  import Parts from "./Parts.svelte";
  import { ap } from "./store.svelte";
  import { partsText, type LogEntry } from "./types";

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
    const rows = ap.log.filter((e) => include(e) && (!needle || partsText(e.parts).toLowerCase().includes(needle)));
    return rows.length > RENDER_LIMIT ? rows.slice(-RENDER_LIMIT) : rows;
  });

  const fmt = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  function onScroll() {
    if (!list) return;
    pinned = list.scrollHeight - list.scrollTop - list.clientHeight < 24;
  }

  $effect(() => {
    void shown.length;
    if (pinned && list) tick().then(() => list && (list.scrollTop = list.scrollHeight));
  });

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
    {#each shown as e (e.id)}
      <div class="row kind-{e.kind}">
        <span class="time">{fmt.format(e.time)}</span>
        <span class="text"><Parts parts={e.parts} /></span>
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
  .toolbar {
    display: flex;
    gap: 0.4rem;
    padding: 0.3rem 0.4rem;
    border-bottom: 1px solid var(--border);
  }
  .filter {
    flex: 1;
    min-width: 0;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 0.2rem 0;
    font-size: 0.85rem;
    user-select: text;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    padding: 0.08rem 0.5rem;
    line-height: 1.35;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .time {
    color: var(--text-dim);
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
  .kind-command .text {
    color: #b7c4d4;
  }
  .empty {
    color: var(--text-dim);
    text-align: center;
    margin-top: 2rem;
  }
  .jump {
    position: absolute;
    right: 1rem;
    bottom: 3.2rem;
    font-size: 0.75rem;
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.4);
  }
</style>
