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
    <div class="overall">
      <div class="overall-head">
        <span class="title">All checks</span>
        {#if totals.known}
          <span
            ><span class="num strong">{totals.done}</span> / <span class="num">{totals.total}</span>
            <span class="dim">· <span class="num">{pct(totals.done, totals.total)}</span>%{totals.known < rows.length ? ` · ${totals.known} of ${rows.length} players known` : ""}</span></span
          >
        {:else}
          <span class="dim">no counts yet</span>
        {/if}
      </div>
    </div>
    <!-- Edge to edge and square, like the In Logic bar: the line under the head. -->
    <div class="bar big"><div style:width="{pct(totals.done, totals.total)}%"></div></div>
    <div class="scroll">
      <table>
        <thead>
          <tr><th>Player</th><th>Game</th><th>Status</th><th class="progress">Checks</th><th>Last activity</th></tr>
        </thead>
        <tbody>
          {#each rows as r (r.key)}
            <tr class:goal={r.status === 30}>
              <td><span class="player" class:me={r.me}>{r.name}</span></td>
              <td class="dim">{r.game}</td>
              <td class="status s{r.status ?? 0}">{r.status === null ? "—" : (CLIENT_STATUS_LABEL[r.status] ?? r.status)}</td>
              <td class="progress">
                {#if r.done !== null && r.total !== null}
                  {@const p = pct(r.done, r.total)}
                  <div class="cell">
                    <div class="bar"><div style:width="{p}%"></div></div>
                    <span class="count num">{r.done} / {r.total}</span>
                    <span class="pct num">{p}%</span>
                  </div>
                {:else if r.note}
                  <span class="dim">{r.note}</span>
                {:else}
                  <span class="dim">—</span>
                {/if}
              </td>
              <td class="dim">{ago(r.activity)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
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
  .overall {
    padding: var(--space-2) var(--space-3);
  }
  .overall-head {
    display: flex;
    justify-content: space-between;
    gap: var(--space-5);
  }
  .strong {
    font-weight: 600;
  }
  .overall .title {
    font-weight: 600;
  }
  .bar.big {
    flex: none;
    height: 5px;
    min-width: 0;
    border-radius: 0;
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--bg-bar);
    text-align: left;
    font-weight: 600;
    padding: var(--space-2) var(--space-3);
  }
  td {
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }
  .progress {
    width: 40%;
  }
  .cell {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  /* Progress in the accent on a quiet track; square, like the In Logic bar. */
  .bar {
    flex: 1;
    height: 5px;
    min-width: 3rem;
    background: var(--bg-hover);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
  .count,
  .pct {
    text-align: right;
  }
  .count {
    min-width: 4.5rem;
  }
  .pct {
    min-width: 2.8rem;
    color: var(--text-dim);
  }
  tr.goal .bar div {
    background: var(--pin-inspect);
  }
  .status.s30 {
    color: var(--pin-inspect);
  }
  .status.s20 {
    color: var(--pin-normal);
  }
  .status.s0 {
    color: var(--text-dim);
  }
  .player.me {
    font-weight: 600;
  }
  .dim {
    color: var(--text-dim);
  }
  .hint,
  .error {
    margin: var(--space-2) var(--space-3);
    color: var(--danger);
  }
</style>
