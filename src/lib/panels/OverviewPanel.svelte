<script lang="ts">
  // Everyone in the multiworld: game, client status and progress. Status
  // comes from the server's data storage; checks for other players come
  // from the web host's tracker when the room's address is given.
  import { onDestroy } from "svelte";
  import { ap } from "../ap/store.svelte";
  import { CLIENT_STATUS_LABEL } from "../ap/types";
  import { fetchWebTracker, openExternal, type WebTracker } from "../overview/client";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();

  const REFRESH_MS = 60_000;
  const storageKey = (seed: string) => `brigantine.webTracker.${seed}`;

  let url = $state("");
  let web: WebTracker | null = $state(null);
  let loading = $state(false);
  let error: string | null = $state(null);
  let fetchedAt: Date | null = $state(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  // The address is remembered per seed.
  let seed: string | null = null;
  $effect(() => {
    const s = ap.room?.seed ?? null;
    if (s === seed) return;
    seed = s;
    web = null;
    error = null;
    url = s ? (localStorage.getItem(storageKey(s)) ?? "") : "";
    schedule();
  });

  async function refresh() {
    if (!url.trim()) return;
    loading = true;
    try {
      web = await fetchWebTracker(url);
      error = null;
      fetchedAt = new Date();
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function schedule() {
    if (timer) clearInterval(timer);
    timer = null;
    if (!url.trim()) return;
    void refresh();
    timer = setInterval(refresh, REFRESH_MS);
  }

  function save() {
    url = url.trim();
    if (seed) {
      if (url) localStorage.setItem(storageKey(seed), url);
      else localStorage.removeItem(storageKey(seed));
    }
    if (!url) web = null;
    schedule();
  }

  onDestroy(() => {
    if (timer) clearInterval(timer);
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
  };

  const rows = $derived.by((): Row[] => {
    const room = ap.room;
    if (!room) return [];
    const webBy = new Map((web?.players ?? []).map((p) => [`${p.team}:${p.player}`, p]));
    return room.players.map((p) => {
      const key = `${p.team}:${p.slot}`;
      const w = webBy.get(key);
      // Our own slots know their progress exactly, without the web host.
      const own = ap.connected.find((s) => s.team === p.team && s.slot === p.slot);
      return {
        key,
        name: p.name,
        game: p.game,
        me: p.me,
        status: p.status ?? w?.status ?? null,
        done: own ? own.checked : (w?.checks_done ?? null),
        total: own ? own.total : (w?.total ?? null),
        activity: w?.last_activity ?? null,
      };
    });
  });

  const totals = $derived.by(() => {
    const known = rows.filter((r) => r.done !== null && r.total !== null);
    return {
      done: known.reduce((n, r) => n + r.done!, 0),
      total: known.reduce((n, r) => n + r.total!, 0),
      goals: rows.filter((r) => r.status === 30).length,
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
    <div class="toolbar">
      <input
        placeholder="Room address for everyone's checks, e.g. https://archipelago.gg/room/…"
        bind:value={url}
        onchange={save}
        onkeydown={(e) => e.key === "Enter" && save()}
        aria-label="Web host room address"
      />
      {#if url.trim()}
        <button onclick={refresh} disabled={loading}>{loading ? "Loading…" : "Refresh"}</button>
      {/if}
      {#if web}
        <button onclick={() => openExternal(web!.tracker_url)} title={web.tracker_url}>Open tracker</button>
      {/if}
    </div>
    {#if error}<p class="error">{error}</p>{/if}
    <div class="summary">
      <span>Seed <code>{ap.room.seed}</code></span>
      {#if ap.room.server_version}<span>Server {ap.room.server_version}</span>{/if}
      <span>Hint cost {ap.room.hint_cost}%</span>
      <span>{totals.goals} of {rows.length} at goal</span>
      {#if totals.known}<span>{totals.done} / {totals.total} checks ({pct(totals.done, totals.total)}%){totals.known < rows.length ? ` for ${totals.known} players` : ""}</span>{/if}
      {#if fetchedAt}<span class="dim">Web tracker read {fetchedAt.toLocaleTimeString()}</span>{/if}
    </div>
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
                  <div class="cell">
                    <div class="bar" title="{pct(r.done, r.total)}%"><div style:width="{pct(r.done, r.total)}%"></div></div>
                    <span>{r.done} / {r.total}</span>
                  </div>
                {:else}
                  <span class="dim">—</span>
                {/if}
              </td>
              <td class="dim">{ago(r.activity)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if !web && !url.trim()}
        <p class="hint">Checks for players you are not connected as come from the web host's tracker: paste the room's address above.</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .overview {
    height: 100%;
    display: flex;
    flex-direction: column;
    font-size: 0.85rem;
  }
  .toolbar {
    display: flex;
    gap: 0.4rem;
    padding: 0.3rem 0.4rem;
    border-bottom: 1px solid var(--border);
  }
  .toolbar input {
    flex: 1;
    min-width: 0;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 1rem;
    padding: 0.3rem 0.6rem;
    border-bottom: 1px solid var(--border);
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
    padding: 0.3rem 0.5rem;
  }
  td {
    padding: 0.2rem 0.5rem;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }
  .progress {
    width: 40%;
  }
  .cell {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .bar {
    flex: 1;
    height: 6px;
    min-width: 3rem;
    border-radius: 3px;
    background: var(--bg-bar);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--pin-normal);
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
  .empty {
    color: var(--text-dim);
    padding: 1rem;
    text-align: center;
  }
  .error {
    margin: 0.3rem 0.5rem;
    color: var(--danger);
  }
</style>
