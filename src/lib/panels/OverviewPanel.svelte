<script lang="ts">
  // The Tracker: everyone in the multiworld with a progress bar each, and the
  // whole multiworld's checks on top. Status comes from the server's data
  // storage. Checks: the user's own slots know theirs; other players' come
  // from the room's relay when it has one, else from read-only tracker logins
  // to their slots, else from the web host's
  // tracker when the room's address is set in the top bar.
  import { onDestroy, onMount } from "svelte";
  import Burger from "@lucide/svelte/icons/hamburger";
  import Skull from "@lucide/svelte/icons/skull";
  import { relay } from "../relay/store.svelte";
  import StateIcon from "../ui/StateIcon.svelte";
  import { ut } from "../ut/store.svelte";
  import { ap } from "../ap/store.svelte";
  import { observe, onProgress, type SlotProgress } from "../overview/client";
  import { webTracker } from "../overview/store.svelte";
  import type { PanelDef } from "../panels";

  let {
    def: _def,
    you = null,
  }: {
    def: PanelDef;
    /** On the relay's web page, where no slot is connected: who is looking. */
    you?: string | null;
  } = $props();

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
    const on = ap.connected.length > 0 && !!ap.room && !relay.covers;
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
    /** When they last did something, in milliseconds. */
    activity: number | null;
    /** Deathlinks sent, which only a relay counts. */
    deaths: number;
    /** Checks in logic now: this app's own answer, else the relay's. */
    inLogic: number | null;
    /** Why live counts are missing for this player. */
    note: string | null;
  };

  const rows = $derived.by((): Row[] => {
    // With no slot connected, on the relay's web page, the relay's are all.
    const list = ap.room?.players ?? relay.players.map((p) => ({ team: p.team, slot: p.slot, name: p.name, game: p.game, me: p.name === you, status: null }));
    const webBy = new Map((webTracker.data?.players ?? []).map((p) => [`${p.team}:${p.player}`, p]));
    const relayBy = new Map(relay.players.map((p) => [`${p.team}:${p.slot}`, p]));
    return list.map((p) => {
      const key = `${p.team}:${p.slot}`;
      const w = webBy.get(key);
      const r = relayBy.get(key);
      const relayOk = (relay.covers || !ap.room) && !!r && r.total !== null;
      // Our own slots know their progress exactly, without the web host;
      // then the relay; then a live tracker login; then the web host.
      const own = ap.connected.find((s) => s.team === p.team && s.slot === p.slot);
      const mine = own && ut.slots[own.id];
      const o = observed[key];
      const liveOk = !!o && o.total > 0;
      return {
        key,
        name: p.name,
        game: p.game,
        me: p.me,
        status: r?.goal ? 30 : (p.status ?? w?.status ?? null),
        done: own ? own.checked : relayOk ? r.checks : liveOk ? o.checked : (w?.checks_done ?? null),
        total: own ? own.total : relayOk ? r.total : liveOk ? o.total : (w?.total ?? null),
        activity: r?.last_check ?? (w?.last_activity ? new Date(w.last_activity).getTime() : null),
        deaths: r?.deaths ?? 0,
        inLogic: r?.goal ? null : mine?.ok ? mine.locations.filter((l) => !l.glitched).length : relayOk ? (r.logic?.in_logic ?? null) : null,
        note: !own && !relayOk && o?.error ? o.error : null,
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

  // Ticks so "5 min ago" stays right between updates.
  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  function ago(t: number | null): string {
    if (!t) return "";
    const ms = Math.max(now - t, 0);
    if (!Number.isFinite(ms)) return "";
    const m = Math.round(ms / 60_000);
    if (m < 1) return "just now";
    if (m < 60) return `${m} min ago`;
    const h = Math.round(m / 60);
    if (h < 48) return `${h} h ago`;
    return `${Math.round(h / 24)} days ago`;
  }

  const pct = (d: number, t: number) => (t > 0 ? Math.round((d / t) * 100) : 0);

  // A row's color follows its progress through the map's pin colors, red
  // to orange to yellow to green, blended so it shifts a little with each
  // check. From the theme's variables, so color-blind palettes apply too.
  const STOPS = ["--pin-none", "--pin-partial", "--pin-sequence", "--pin-normal"];
  function progressColor(p: number): string {
    const x = (Math.min(Math.max(p, 0), 99.99) / 100) * (STOPS.length - 1);
    const i = Math.floor(x);
    const t = Math.round((x - i) * 100);
    return `color-mix(in srgb, var(${STOPS[i]}), var(${STOPS[i + 1]}) ${t}%)`;
  }
</script>

<div class="overview">
  {#if !ap.room && !relay.players.length}
    <p class="empty">Connect a slot to see the multiworld.</p>
  {:else}
    {#if error}<p class="error">{error}</p>{/if}
    <!-- Each row is its own bar: a wash of the player's color fills it from
         the left to their progress, ending in a bright edge. -->
    {@const all = totals.known ? pct(totals.done, totals.total) : 0}
    <div class="row overall" style:--c={totals.known ? progressColor(all) : null}>
      <div class="fill" class:edge={all > 0} style:width="{all}%"></div>
      <div class="line">
        <span class="who">
          <span class="title">All Checks</span>
          <!-- On the title line, not a line of its own, so the row keeps
               one height however many players are known. -->
          {#if totals.known && totals.known < rows.length}
            <span class="dim small">{totals.known} of {rows.length} players</span>
          {/if}
        </span>
        {#if totals.known}
          <span class="right">
            <span class="dim num">{totals.done} / {totals.total}</span>
            <span class="pct big num">{all}%</span>
          </span>
        {:else}
          <span class="dim">no counts yet</span>
        {/if}
      </div>
    </div>
    <div class="scroll">
      {#each rows as r (r.key)}
        {@const known = r.done !== null && r.total !== null}
        {@const p = known ? pct(r.done!, r.total!) : 0}
        <div class="row" class:goal={r.status === 30} style:--c={known ? progressColor(p) : null}>
          <div class="fill" class:edge={p > 0} style:width="{p}%"></div>
          <div class="line">
            <span class="who">
              <span class="player name" class:me={r.me}>{r.name}</span>
              <span class="dim game">{r.game}</span>
              {#if r.activity}<span class="dim">· {ago(r.activity)}</span>{/if}
            </span>
            {#if known}
              <span class="right">
                {#if r.deaths}
                  <span class="deaths num" title="{r.deaths} deathlink{r.deaths === 1 ? '' : 's'} sent"><Skull size={12} aria-label="Deathlinks sent" /> {r.deaths}</span>
                {/if}
                {#if r.inLogic && r.status !== 30}
                  <span class="logic num" title="{r.inLogic} check{r.inLogic === 1 ? '' : 's'} in logic now"><StateIcon kind="in" size={12} /> {r.inLogic}<span class="sr"> in logic</span></span>
                {:else if r.inLogic === 0 && r.status !== 30 && r.done! < r.total!}
                  <!-- Stuck until someone sends an item: "BK mode", as in
                       time for a trip to Burger King. -->
                  <span class="bk" title="BK'd: nothing in logic right now"><Burger size={14} aria-hidden="true" /><span class="sr">BK'd: nothing in logic</span></span>
                {/if}
                <span class="dim num">{r.done} / {r.total}</span>
                <span class="pct num">{r.status === 30 ? "Goal" : `${p}%`}</span>
              </span>
            {:else}
              <span class="dim note" title={r.note ?? undefined}>{r.note ?? "No count yet"}</span>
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
  /* Rows are separate bars with the panel showing between them. */
  .scroll {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    /* The scrollbar's room is always kept, as the right padding, so the
       numbers line up with All Checks whether or not the list scrolls. */
    scrollbar-gutter: stable;
    padding: var(--space-1) 0 var(--space-2) var(--space-2);
  }
  /* --c is the row's color: set from its progress (progressColor), blue once
     a player has reached their goal, the accent until there is a count. */
  .row {
    --c: var(--accent);
    position: relative;
    flex: none;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--bg-field);
  }
  .row.goal {
    --c: var(--pin-inspect) !important;
  }
  /* All checks: a heading over the player bars, on its own thin track. */
  .overall {
    flex: none;
    margin: var(--space-2) 10px var(--space-1) var(--space-2);
    padding-block: var(--space-2);
  }
  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    box-sizing: border-box;
    max-width: 100%;
    background: color-mix(in srgb, var(--c) 18%, transparent);
    transition: width 500ms ease-out;
    pointer-events: none;
  }
  .fill.edge {
    border-right: 2px solid var(--c);
  }
  .overall .fill {
    background: color-mix(in srgb, var(--c) 24%, transparent);
  }
  .line {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--space-4);
  }
  .who {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .right {
    flex: none;
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
  }
  .deaths {
    color: #e2847a;
  }
  .logic {
    color: var(--pin-normal);
  }
  .bk {
    color: var(--pin-none);
  }
  /* For screen readers: the icon carries this for everyone else. */
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .logic :global(svg),
  .bk :global(svg),
  .deaths :global(svg) {
    vertical-align: -0.1em;
  }
  .pct {
    min-width: 3.2rem;
    text-align: right;
    font-size: 1rem;
    font-weight: 700;
  }
  .pct.big {
    font-size: 1.1rem;
  }
  .title {
    font-size: 1rem;
    font-weight: 600;
  }
  .name {
    font-size: 1.05rem;
  }
  .game {
    margin-left: var(--space-2);
  }
  .small {
    margin-left: var(--space-2);
    font-size: var(--text-sm);
  }
  .note {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
