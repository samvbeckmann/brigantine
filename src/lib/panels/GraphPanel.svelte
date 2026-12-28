<script lang="ts">
  // Checks done, checks in logic or deaths over time, a line per player, or the
  // checks left, stacked, from the room's relay. A skull on a checks or in-logic line is a deathlink that player
  // sent; shaded spans are when the relay was away, so checks made then show
  // up at the end of the span, and deaths then are not known. Stretches when nothing happened for
  // hours are cut out.
  import { onMount } from "svelte";
  import { ap } from "../ap/store.svelte";
  import { colors } from "../relay/colors.svelte";
  import { relay } from "../relay/store.svelte";
  import { at, deathSteps, duration, peak, quietCuts, readHistory, remainingSteps, stack, timeScale, timeTicks, valueTicks, type Point } from "../relay/graph";
  import OptionsMenu from "../ui/OptionsMenu.svelte";
  import Select from "../ui/Select.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import type { PanelDef } from "../panels";

  let { def: _def }: { def: PanelDef } = $props();

  const HOUR = 3_600_000;
  const RANGES = [
    { value: 0, label: "All time" },
    { value: 7 * 24 * HOUR, label: "Last 7 days" },
    { value: 24 * HOUR, label: "Last 24 hours" },
    { value: 3 * HOUR, label: "Last 3 hours" },
  ];

  const KEY = "brigantine.graph";
  type Show = "checks" | "left" | "logic" | "deaths";
  const SHOWS: { value: Show; label: string; title?: string }[] = [
    { value: "checks", label: "Checks" },
    { value: "left", label: "Remaining", title: "Checks left to do, each player's on top of the others'" },
    { value: "logic", label: "In logic", title: "Checks each player could do at the time, without sequence breaks" },
    { value: "deaths", label: "Deaths", title: "Deathlinks each player has sent" },
  ];
  type Prefs = { show: Show; range: number; unit: "percent" | "count"; deaths: boolean; cut: boolean };
  let prefs: Prefs = $state({ show: "checks", range: 0, unit: "percent", deaths: true, cut: true });
  try {
    Object.assign(prefs, JSON.parse(localStorage.getItem(KEY) ?? "{}"));
  } catch {
    // Unreadable: the defaults.
  }
  function set(p: Partial<Prefs>) {
    Object.assign(prefs, p);
    localStorage.setItem(KEY, JSON.stringify(prefs));
  }

  let hidden: Record<string, boolean> = $state({});

  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(t);
  });

  const history = $derived(readHistory(relay.history));
  const byDeaths = $derived(prefs.show === "deaths");
  const byChecks = $derived(prefs.show === "checks");
  /** Stacked, so the top of the graph is what the whole room has left. */
  const byLeft = $derived(prefs.show === "left");
  const percent = $derived(byChecks && prefs.unit === "percent");
  const lines = $derived(
    byDeaths
      ? deathSteps(history)
      : byChecks
        ? history.steps
        : byLeft
          ? remainingSteps(history, relay.players.map((p) => ({ key: `${p.team}:${p.slot}`, total: p.total })))
          : history.logic,
  );
  /** Stretches the lines can be wrong in. A gap nothing was checked in
   *  leaves the checks right, and what is in logic; missed deaths can't be learned later. */
  const gaps = $derived(byDeaths ? history.gaps : history.gaps.filter((g) => g.missed));

  const players = $derived(
    relay.players.map((p) => {
      const key = `${p.team}:${p.slot}`;
      const known = ap.room?.players.find((r) => r.team === p.team && r.slot === p.slot);
      return {
        key,
        name: known?.name ?? p.name,
        me: known?.me ?? false,
        color: colors.of(p.team, p.slot),
        total: p.total,
        steps: lines.get(key) ?? [],
      };
    }),
  );
  const shown = $derived(players.filter((p) => !hidden[p.key]));
  type Player = (typeof players)[number];

  /** For the stack, from the bottom up: the biggest game first, so the order
   *  stays the same as the checks get done. */
  const bands = $derived.by(() => {
    if (!byLeft) return [];
    const list = shown.filter((p) => p.steps.length).sort((a, b) => (b.total ?? 0) - (a.total ?? 0));
    const tops = stack(list.map((p) => p.steps));
    return list.map((p, i) => ({ p, top: tops[i], under: tops[i - 1] ?? null }));
  });
  const topOf = $derived(new Map(bands.map((b) => [b.p.key, b.top])));

  // -- scales --

  /** The height a name at a line end needs. */
  const NAME = 16;

  let width = $state(0);
  let height = $state(0);

  /** The newest moment: now, unless the room is over. */
  const to = $derived(relay.status?.state === "archived" ? (relay.history.at(-1)?.time ?? now) : Math.max(now, relay.history.at(-1)?.time ?? 0));
  const from = $derived.by(() => {
    const first = history.start ?? to - HOUR;
    // At least ten minutes, so a new room does not fill the width with seconds.
    return Math.min(prefs.range ? Math.max(first, to - prefs.range) : first, to - HOUR / 6);
  });

  /** The same whatever is graphed, and whoever is hidden, so the graph
   *  does not shift when switching between them. */
  const cuts = $derived(prefs.cut ? quietCuts(history.active, from, to) : []);
  /** With room above for the lengths of the cuts, when there are any. */
  const pad = $derived({ top: cuts.length ? 22 : 10, bottom: 22, left: 44 });

  const value = (p: Player, n: number) => (!percent ? n : p.total ? (n / p.total) * 100 : 0);

  /** How high a player's line is at a moment. */
  const level = (p: Player, t: number) => (byLeft ? at(topOf.get(p.key) ?? [], t) : value(p, at(p.steps, t)));

  const highest = $derived(byLeft ? peak(bands.at(-1)?.top ?? [], from) : Math.max(...shown.map((p) => value(p, peak(p.steps, from)))));
  const ticks = $derived(valueTicks(Math.max(highest, percent ? 4 : 5), Math.floor((height - pad.top - pad.bottom) / 40)));
  const top = $derived(ticks.at(-1)!);

  /** Names at the line ends, when there are few. Ones that would collide are
   *  moved apart, in the lines' order and as little as they can be. */
  const labels = $derived.by(() => {
    if (shown.length > 4 || width < 420) return [];
    const list = shown
      .filter((p) => p.steps.length)
      .map((p) => ({ p, y: y(level(p, to)) }))
      .sort((a, b) => a.y - b.y);
    const room = height - pad.top - pad.bottom - (list.length - 1) * NAME;
    if (room < 0) return [];
    // With the space the names above it need taken off, a name collides when
    // it is higher than the one before; those that do share their average.
    const groups: { y: number; n: number }[] = [];
    list.forEach((l, i) => {
      let g = { y: l.y - i * NAME, n: 1 };
      while (groups.length && groups.at(-1)!.y > g.y) {
        const b = groups.pop()!;
        g = { y: (b.y * b.n + g.y * g.n) / (b.n + g.n), n: b.n + g.n };
      }
      groups.push(g);
    });
    const spots = groups.flatMap((g) => Array<number>(g.n).fill(Math.min(Math.max(g.y, pad.top), pad.top + room)));
    return list.map((l, i) => ({ p: l.p, y: spots[i] + i * NAME }));
  });
  const right = $derived(shown.length <= 4 && width >= 420 ? 110 : 14);

  const plotWidth = $derived(Math.max(width - pad.left - right, 1));
  const scale = $derived(timeScale(from, to, cuts, plotWidth, 6));
  const x = (t: number) => pad.left + scale.x(t);
  const y = (v: number) => height - pad.bottom - (v / top) * Math.max(height - pad.top - pad.bottom, 1);
  /** How long each cut is, to the hour, over it. One that would run into the
   *  one before is left out; hovering still tells. */
  const lengths = $derived.by(() => {
    const out: { x: number; label: string; half: number }[] = [];
    for (const c of cuts) {
      const label = duration(Math.round((c.quiet.end - c.quiet.start) / HOUR) * HOUR);
      const l = { x: (x(c.start) + x(c.end)) / 2, label, half: label.length * 3.5 + 3 };
      const before = out.at(-1);
      if (!before || l.x - l.half >= before.x + before.half) out.push(l);
    }
    return out;
  });

  const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
  /** Round times, and first the time after each cut, with its date when that
   *  is another day. Whichever would run into those is left out. */
  const times = $derived.by(() => {
    const round = timeTicks(from, to, Math.floor(plotWidth / 90), scale.kept);
    if (!cuts.length) return round;
    const out: { t: number; label: string }[] = [];
    const half = (label: string) => label.length * 3.1 + 5;
    const add = (tick: { t: number; label: string }) => {
      const px = x(tick.t);
      const w = half(tick.label);
      if (px + w > width || out.some((o) => Math.abs(x(o.t) - px) < half(o.label) + w)) return;
      out.push(tick);
    };
    for (const c of cuts) {
      const sameDay = new Date(c.start).toDateString() === new Date(c.end).toDateString();
      add({ t: c.end, label: (sameDay ? clock : stamp).format(c.end) });
    }
    for (const r of round) if (!cuts.some((c) => r.t > c.start && r.t < c.end)) add(r);
    return out;
  });

  function path(steps: Point[], of: (n: number) => number): string {
    const start = at(steps, from);
    let d = `M${x(Math.max(from, steps[0].t)).toFixed(1)},${y(of(steps[0].t > from ? steps[0].n : start)).toFixed(1)}`;
    for (const s of steps) if (s.t > from) d += `H${x(s.t).toFixed(1)}V${y(of(s.n)).toFixed(1)}`;
    return `${d}H${x(to).toFixed(1)}`;
  }
  const same = (n: number) => n;

  /** Between the top of a band and the one under it. */
  function area(top: Point[], under: Point[] | null): string {
    const left = x(Math.max(from, top[0].t)).toFixed(1);
    if (!under) return `${path(top, same)}V${y(0).toFixed(1)}H${left}Z`;
    // The lower edge is walked backward: down each step, then left.
    let d = `V${y(at(under, to)).toFixed(1)}`;
    for (let i = under.length - 1; i > 0 && under[i].t > from; i--) d += `H${x(under[i].t).toFixed(1)}V${y(under[i - 1].n).toFixed(1)}`;
    return `${path(top, same)}${d}H${left}Z`;
  }

  /** Deaths of one player closer together than a marker share it, with
   *  their number on top. */
  const marks = $derived.by(() => {
    if (!byDeaths && !prefs.deaths) return [];
    const last = new Map<string, Mark>();
    const out: Mark[] = [];
    for (const d of history.deaths) {
      const p = shown.find((s) => s.key === d.key);
      if (!p || d.t < from) continue;
      const px = x(d.t);
      const near = last.get(d.key);
      if (near && px - near.x < 18) {
        near.n++;
        continue;
      }
      const m = { x: px, y: y(level(p, d.t)), p, n: 1 };
      last.set(d.key, m);
      out.push(m);
    }
    return out;
  });
  type Mark = { x: number; y: number; p: Player; n: number };

  // -- readout --

  let cursor: number | null = $state(null);

  function point(e: PointerEvent) {
    const box = (e.currentTarget as Element).getBoundingClientRect();
    // The app can be zoomed, so go by proportion, not pixels.
    const px = ((e.clientX - box.left) / box.width) * width;
    cursor = Math.min(Math.max(scale.t(px - pad.left), from), to);
  }

  function key(e: KeyboardEvent) {
    const dir = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (e.key === "Escape") cursor = null;
    if (!dir) return;
    e.preventDefault();
    cursor = Math.min(Math.max(scale.t(scale.x(cursor ?? to) + (dir * plotWidth) / 40), from), to);
  }

  const stamp = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });

  const readout = $derived.by(() => {
    if (cursor === null) return null;
    const t = cursor;
    const cut = cuts.find((c) => t > c.start && t < c.end) ?? null;
    return {
      t,
      cut,
      away: gaps.some((g) => (cut?.end ?? t) >= g.start && (cut?.start ?? t) <= g.end),
      // What was in logic is not known before the first count.
      rows: (byChecks || byDeaths ? shown : shown.filter((p) => p.steps.length && p.steps[0].t <= t))
        .map((p) => ({ p, n: at(p.steps, t) }))
        // The stack's from the top down, as drawn.
        .sort((a, b) => (byLeft ? level(b.p, t) - level(a.p, t) || (a.p.total ?? 0) - (b.p.total ?? 0) : value(b.p, b.n) - value(a.p, a.n))),
      all: byLeft && bands.length > 1 ? at(bands.at(-1)!.top, t) : null,
      deaths: marks.filter((m) => Math.abs(m.x - x(t)) <= 9),
    };
  });
  const pct = (p: Player, n: number) => (p.total ? `${Math.round((n / p.total) * 100)}%` : "–");
</script>

<div class="graph">
  {#if !relay.link}
    <p class="empty">The graph comes from a Brigantine Relay, which records the room around the clock. {ap.room ? "Add the relay link" : "Connect a slot, then add the relay link"} under <strong>Room</strong> in the top bar.</p>
  {:else if !relay.players.length}
    <p class="empty" class:bad={!!relay.error}>{relay.error ?? "Reading the room's history…"}</p>
  {:else}
    <div class="toolbar">
      <Select
        label="What to graph"
        value={prefs.show}
        options={SHOWS}
        onchange={(v) => set({ show: v })}
      />
      <Select label="Time range" value={prefs.range} options={RANGES} onchange={(v) => set({ range: v })} />
      <div class="legend">
        {#each players as p (p.key)}
          <button class="key" class:off={hidden[p.key]} aria-pressed={!hidden[p.key]} title={hidden[p.key] ? "Show" : "Hide"} onclick={() => (hidden[p.key] = !hidden[p.key])}>
            <span class="line" style:background={p.color}></span>{p.name}
          </button>
        {/each}
      </div>
      <OptionsMenu label="Graph options">
        <Toggle checked={prefs.cut} onchange={(on) => set({ cut: on })} title="Leave out stretches of two hours or more when nothing happened">Cut out quiet stretches</Toggle>
        {#if byChecks}
        <Toggle checked={prefs.unit === "percent"} onchange={(on) => set({ unit: on ? "percent" : "count" })} title="Off: the number of checks, so bigger games rise higher">Percent of each game</Toggle>
        {/if}
        {#if !byDeaths}<Toggle checked={prefs.deaths} onchange={(on) => set({ deaths: on })}>Deathlinks</Toggle>{/if}
      </OptionsMenu>
    </div>
    <div class="plot" bind:clientWidth={width} bind:clientHeight={height}>
      {#if width && height}
        <!-- Focusable so the arrow keys can move the readout. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <svg
          viewBox="0 0 {width} {height}"
          role="img"
          tabindex="0"
          aria-label="{byDeaths ? 'Deaths' : byChecks ? 'Checks' : byLeft ? 'Checks left' : 'Checks in logic'} over time. Left and right arrow keys read values along it."
          onpointerdown={point}
          onpointermove={point}
          onpointerleave={(e) => e.pointerType === "mouse" && (cursor = null)}
          onkeydown={key}
          onblur={() => (cursor = null)}
        >
          <defs>
            <clipPath id="graph-clip"><rect x={pad.left} y="0" width={Math.max(width - pad.left - right + 1, 0)} height={height} /></clipPath>
            <pattern id="graph-cut" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect class="cut-back" width="4" height="4" />
              <rect class="cut-stripe" width="1.5" height="4" />
            </pattern>
          </defs>
          <g clip-path="url(#graph-clip)">
            {#each gaps as g (g.start)}
              {#if g.end > from}
                <rect class="gap" x={x(g.start)} y={pad.top} width={Math.max(x(g.end) - x(g.start), 1)} height={Math.max(height - pad.top - pad.bottom, 0)} />
              {/if}
            {/each}
          </g>
          {#each ticks as v (v)}
            <line class="grid" x1={pad.left} x2={width - right} y1={y(v)} y2={y(v)} />
            <text class="tick" x={pad.left - 8} y={y(v)} dy="0.32em" text-anchor="end">{v.toLocaleString()}{percent ? "%" : ""}</text>
          {/each}
          {#each times as t (t.t)}
            <text class="tick" x={x(t.t)} y={height - 6} text-anchor="middle">{t.label}</text>
          {/each}
          <!-- Over the gridlines, under the players' lines. -->
          {#each cuts as c (c.start)}
            <rect class="cut" x={x(c.start)} y={pad.top} width={x(c.end) - x(c.start)} height={Math.max(height - pad.top - pad.bottom, 0)} fill="url(#graph-cut)" />
          {/each}
          {#each lengths as l (l.x)}
            <text class="tick" x={l.x} y={pad.top - 7} text-anchor="middle">{l.label}</text>
          {/each}
          <g clip-path="url(#graph-clip)">
            {#if byLeft}
              {#each bands as b (b.p.key)}
                <path class="band" d={area(b.top, b.under)} fill={b.p.color} />
              {/each}
              <!-- The lowest last, so a finished player's line, with no band left,
                   is under the one it lies on. -->
              {#each bands.toReversed() as b (b.p.key)}
                <path class="series" d={path(b.top, same)} stroke={b.p.color} />
              {/each}
            {:else}
              {#each shown as p (p.key)}
                {#if p.steps.length}<path class="series" d={path(p.steps, (n) => value(p, n))} stroke={p.color} />{/if}
              {/each}
            {/if}
          </g>
          <!-- On the checks and in-logic lines; a deaths line steps up at each one. -->
          {#each byDeaths ? [] : marks as m, i (i)}
            <g class="skull" transform="translate({m.x - 7} {m.y - 7})">
              <circle cx="7" cy="7" r="8.5" />
              <!-- Lucide's skull, at 14px. -->
              <g transform="scale(0.583)" stroke={m.p.color}>
                <path d="m12.5 17-.5-1-.5 1h1z" /><path d="M15 22a1 1 0 0 0 1-1v-1a2 2 0 0 0 1.56-3.25 8 8 0 1 0-11.12 0A2 2 0 0 0 8 20v1a1 1 0 0 0 1 1z" /><path d="M15 12h.01M9 12h.01" />
              </g>
            </g>
          {/each}
          <!-- Over every skull; under its own when there is no room above. -->
          {#each byDeaths ? [] : marks as m, i (i)}
            {#if m.n > 1}<text class="deaths" x={m.x} y={m.y < 26 ? m.y + 20 : m.y - 11} text-anchor="middle">{m.n}</text>{/if}
          {/each}
          {#each labels as l (l.p.key)}
            <line class="series" x1={width - right + 8} x2={width - right + 16} y1={l.y} y2={l.y} stroke={l.p.color} />
            <text class="name" x={width - right + 22} y={l.y} dy="0.32em">{l.p.name.length > 12 ? `${l.p.name.slice(0, 11)}…` : l.p.name}</text>
          {/each}
          {#if readout}
            <line class="cross" x1={x(readout.t)} x2={x(readout.t)} y1={pad.top} y2={height - pad.bottom} />
            {#each readout.rows as r (r.p.key)}
              {#if r.p.steps.length}<circle class="dot" cx={x(readout.t)} cy={y(level(r.p, readout.t))} r="4" fill={r.p.color} />{/if}
            {/each}
          {/if}
        </svg>
        {#if !lines.size}<p class="none">{byDeaths ? "No deaths yet." : byChecks || byLeft ? "No checks yet." : "The relay has no in-logic counts yet."}</p>{/if}
        {#if readout}
          <div
            class="tip"
            role="status"
            style:left={x(readout.t) < width / 2 ? `${x(readout.t) + 12}px` : null}
            style:right={x(readout.t) < width / 2 ? null : `${width - x(readout.t) + 12}px`}
          >
            {#if readout.cut}
              <div class="when">{stamp.formatRange(readout.cut.quiet.start, readout.cut.quiet.end)}</div>
              <div class="when">{duration(readout.cut.quiet.end - readout.cut.quiet.start)} of inactivity</div>
            {:else}
              <div class="when">{stamp.format(readout.t)}</div>
            {/if}
            {#each readout.rows as r (r.p.key)}
              <div class="r"><span class="line" style:background={r.p.color}></span><strong>{percent ? pct(r.p, r.n) : r.n.toLocaleString()}</strong><span class="who">{r.p.name}</span>{#if byChecks}<span class="alt">{percent ? `${r.n} / ${r.p.total ?? "?"}` : pct(r.p, r.n)}</span>{:else if byLeft}<span class="alt">{pct(r.p, r.n)} left</span>{/if}</div>
            {/each}
            {#if readout.all !== null}
              <div class="r all"><span class="line"></span><strong>{readout.all.toLocaleString()}</strong><span class="who">Total</span></div>
            {/if}
            {#each readout.deaths as d, i (i)}
              <div class="death">{d.p.name} died{d.n > 1 ? ` ${d.n} times` : ""}</div>
            {/each}
            {#if readout.away}<div class="away">The relay was away{byDeaths ? ", so deaths then are missing" : ""}</div>{/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .graph {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
    font-size: var(--text-sm);
  }
  .toolbar {
    align-items: center;
  }
  .legend {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-0) var(--space-2);
    background: none;
    border-color: transparent;
    font-size: var(--text-sm);
  }
  .key:hover {
    background: var(--bg-hover);
  }
  .key.off {
    color: var(--text-dim);
    text-decoration: line-through;
  }
  .key.off .line {
    opacity: 0.3;
  }
  .line {
    flex: none;
    width: 14px;
    height: 2px;
    border-radius: 1px;
  }
  .plot {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  svg {
    /* A finger along the graph reads it; up and down still scrolls. */
    touch-action: pan-y;
  }
  svg:focus {
    outline: none;
  }
  svg:focus-visible {
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }
  .grid {
    stroke: var(--border);
  }
  .gap {
    fill: var(--text-dim);
    opacity: 0.12;
  }
  .cut-back {
    fill: var(--bg-panel);
  }
  .cut-stripe {
    fill: var(--text-faint);
    opacity: 0.6;
  }
  .tick {
    fill: var(--text-dim);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .name {
    fill: var(--text);
    font-size: var(--text-sm);
  }
  .series {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  /* Faint, as the line on top says whose it is. */
  .band {
    opacity: 0.22;
  }
  /* Outlined in the panel's color, so the line behind does not cut it. */
  .deaths {
    fill: var(--text);
    stroke: var(--bg-panel);
    stroke-width: 3;
    paint-order: stroke;
    font-size: var(--text-xs);
    font-weight: 700;
  }
  .skull circle {
    fill: var(--bg-panel);
  }
  .skull path {
    fill: none;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .cross {
    stroke: var(--text-dim);
    opacity: 0.6;
  }
  .dot {
    stroke: var(--bg-panel);
    stroke-width: 2;
  }
  .tip {
    position: absolute;
    top: 10px;
    max-width: 18rem;
    padding: var(--space-2) var(--space-3);
    background: var(--bg-float, var(--bg-panel));
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.4);
    pointer-events: none;
  }
  .when,
  .alt,
  .away {
    color: var(--text-dim);
  }
  .r {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-variant-numeric: tabular-nums;
  }
  .r strong {
    min-width: 2.4rem;
  }
  .r.all {
    margin-top: var(--space-1);
    padding-top: var(--space-1);
    border-top: 1px solid var(--border);
  }
  .who {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .alt {
    margin-left: var(--space-3);
  }
  .death {
    color: var(--death);
  }
  .none {
    position: absolute;
    inset: 40% 0 auto;
    text-align: center;
    color: var(--text-dim);
    pointer-events: none;
  }
  .empty {
    margin: var(--space-4);
    font-size: var(--text-md);
    color: var(--text-dim);
  }
  .empty.bad {
    color: var(--danger);
  }
</style>
