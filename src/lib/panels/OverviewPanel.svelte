<script lang="ts">
  // The Tracker: everyone in the multiworld with a progress bar each, and the
  // whole multiworld's checks on top. Status comes from the server's data
  // storage. Checks: the user's own slots know theirs; other players' come
  // from read-only tracker logins to their slots, else from the web host's
  // tracker when the room's address is set in the top bar.
  import { onDestroy, onMount } from "svelte";
  import { ap } from "../ap/store.svelte";
  import { CLIENT_STATUS_LABEL } from "../ap/types";
  import { observe, onProgress, type SlotProgress } from "../overview/client";
  import { webTracker } from "../overview/store.svelte";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();

  let error: string | null = $state(null);

  // Other players' progress from tracker logins, by "team:slot".
  let observed: Record<string, SlotProgress> = $state({});
  const keep = (p: SlotProgress) => (observed = { ...observed, [`${p.team}:${p.slot}`]: p });

  let seed: string | null = null;
  $effect(() => {
    const s = ap.room?.seed ?? null;
    if (s === seed) return;
    seed = s;
    error = null;
    observed = {};
  });

  // Follow every other player while a slot is connected; asking again when
  // players join picks up the new ones.
  $effect(() => {
    const on = ap.connected.length > 0 && !!ap.room;
    void ap.room?.players.length;
    void ap.connected.length;
    if (!on) observed = {};
    observe(on).then((list) => list.forEach(keep), (e) => (error = String(e)));
  });

  let unlisten: (() => void) | null = null;
  onMount(() => {
    onProgress(keep).then((u) => (unlisten = u));
  });

  onDestroy(() => {
    unlisten?.();
    void observe(false);
  });

  type Row = {
    key: string;
    name: string;
    game: string;
    me: boolean;
    status: number | null;
    done: number | null;
    total: number | null;
    activity: string | null;
    /** Why live counts are missing for this player. */
    note: string | null;
  };

  const rows = $derived.by((): Row[] => {
    const room = ap.room;
    if (!room) return [];
    const webBy = new Map((webTracker.data?.players ?? []).map((p) => [`${p.team}:${p.player}`, p]));
    return room.players.map((p) => {
      const key = `${p.team}:${p.slot}`;
      const w = webBy.get(key);
      // Our own slots know their progress exactly, without the web host;
      // then a live tracker login; then the web host.
      const own = ap.connected.find((s) => s.team === p.team && s.slot === p.slot);
      const o = observed[key];
      const liveOk = !!o && o.total > 0;
      return {
        key,
        name: p.name,
        game: p.game,
        me: p.me,
        status: p.status ?? w?.status ?? null,
        done: own ? own.checked : liveOk ? o.checked : (w?.checks_done ?? null),
        total: own ? own.total : liveOk ? o.total : (w?.total ?? null),
        activity: w?.last_activity ?? null,
        note: !own && o?.error ? o.error : null,
      };
    });
  });

  const totals = $derived.by(() => {
    const known = rows.filter((r) => r.done !== null && r.total !== null);
    return {
      done: known.reduce((n, r) => n + r.done!, 0),
      total: known.reduce((n, r) => n + r.total!, 0),
      known: known.length,
    };
  });

  function ago(t: string | null): string {
    if (!t) return "";
    const ms = Date.now() - new Date(t).getTime();
    if (!Number.isFinite(ms)) return "";
    const m = Math.round(ms / 60_000);
    if (m < 1) return "just now";
    if (m < 60) return `${m} min ago`;
    const h = Math.round(m / 60);
    if (h < 48) return `${h} h ago`;
    return `${Math.round(h / 24)} days ago`;
  }

  const pct = (d: number, t: number) => (t > 0 ? Math.round((d / t) * 100) : 0);
</script>

<div class="overview">
  {#if !ap.room}
    <p class="empty">Connect a slot to see the multiworld.</p>
  {:else}
    {#if error}<p class="error">{error}</p>{/if}
    <!-- Percent first, then the label and count over the bar; every player
         row below has the same shape. -->
    <div class="overall">
      <span class="big num">{totals.known ? `${pct(totals.done, totals.total)}%` : "—"}</span>
      <div class="body">
        <div class="line">
          <span class="title">All checks</span>
          {#if totals.known}
            <span class="dim"
              ><span class="num">{totals.done}</span> / <span class="num">{totals.total}</span>{totals.known < rows.length
                ? ` · ${totals.known} of ${rows.length} players known`
                : ""}</span
            >
          {:else}
            <span class="dim">no counts yet</span>
          {/if}
        </div>
        <div class="bar overall-bar"><div style:width="{pct(totals.done, totals.total)}%"></div></div>
      </div>
    </div>
    <div class="scroll">
      {#each rows as r (r.key)}
        {@const known = r.done !== null && r.total !== null}
        {@const p = known ? pct(r.done!, r.total!) : 0}
        <div class="row" class:goal={r.status === 30}>
          <span class="big num">{r.status === 30 ? "Goal" : known ? `${p}%` : "—"}</span>
          <div class="body">
            <div class="line">
              <span class="who">
                <span class="player" class:me={r.me}>{r.name}</span>
                <span class="dim">· {r.game}</span>
                {#if r.status !== null && r.status !== 30}
                  <span class="status s{r.status}">· {CLIENT_STATUS_LABEL[r.status] ?? r.status}</span>
                {/if}
                {#if r.activity}<span class="dim">· {ago(r.activity)}</span>{/if}
              </span>
              {#if known}<span class="dim num count">{r.done} / {r.total}</span>{/if}
            </div>
            {#if known}
              <div class="bar"><div style:width="{p}%"></div></div>
            {:else}
              <span class="dim note">{r.note ?? "No count yet"}</span>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .overview {
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: var(--text-md);
  }
  .overall,
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
  }
  .overall {
    flex: none;
    padding-block: var(--space-3);
    border-bottom: 1px solid var(--border);
  }
  .row {
    border-bottom: 1px solid var(--border);
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  /* The percent leads each row, in a fixed column so the bars line up. */
  .big {
    flex: none;
    width: 3.2rem;
    font-size: 1.05rem;
    font-weight: 600;
  }
  .overall .big {
    width: 3.2rem;
    font-size: 1.4rem;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .line {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--space-4);
    margin-bottom: var(--space-1);
  }
  .who {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
  }
  .title {
    font-weight: 600;
  }
  .bar {
    /* Square, like the In Logic bar. */
    height: 5px;
    background: var(--bg-hover);
    overflow: hidden;
  }
  .overall-bar {
    height: 7px;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
  .row.goal .big {
    color: var(--pin-inspect);
  }
  .row.goal .bar div {
    background: var(--pin-inspect);
  }
  .note {
    font-size: var(--text-sm);
  }
  .status {
    color: var(--text-dim);
  }
  .status.s20 {
    color: var(--pin-normal);
  }
  .player.me {
    font-weight: 600;
  }
  .dim {
    color: var(--text-dim);
  }
  .error {
    margin: var(--space-2) var(--space-3);
    color: var(--danger);
  }
  .empty {
    margin: var(--space-4);
    color: var(--text-dim);
  }
</style>
