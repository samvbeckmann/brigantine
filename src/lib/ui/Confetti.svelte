<script lang="ts">
  // Confetti over the whole window for as long as `on`; what is in the air
  // then falls out. Clicks go through it. None when Windows' animation
  // effects are off.
  import { onDestroy, untrack } from "svelte";

  let { on, palette }: { on: boolean; palette: string[] } = $props();

  /** How long the shower takes to reach full strength, in seconds. */
  const BUILD = 4.5;
  const GRAVITY = 900;

  type Piece = {
    x: number;
    y: number;
    vx: number;
    vy: number;
    w: number;
    h: number;
    /** Which of the palette's colors, from 0 to 1. */
    shade: number;
    angle: number;
    spin: number;
    /** Where it is in its tumble, which makes it look thin and wide in turn. */
    flip: number;
    flipSpeed: number;
    /** Seconds until it appears. */
    wait: number;
    /** Part of the shower: goes around again. */
    rains: boolean;
  };

  let canvas: HTMLCanvasElement | undefined = $state();
  let frame = 0;

  $effect(() => {
    if (on) untrack(start);
  });

  const between = (a: number, b: number) => a + Math.random() * (b - a);

  function makePieces(width: number, height: number): Piece[] {
    const piece = (at: Pick<Piece, "x" | "y" | "vx" | "vy" | "wait" | "rains">): Piece => ({
      ...at,
      w: between(7, 12),
      h: between(9, 16),
      shade: Math.random(),
      angle: between(0, Math.PI * 2),
      spin: between(-5, 5),
      flip: between(0, Math.PI * 2),
      flipSpeed: between(5, 12),
    });
    const pieces: Piece[] = [];
    // A burst from each lower corner, fast enough to reach the top.
    const up = Math.sqrt(2 * GRAVITY * height) * 1.25;
    for (let i = 0; i < 160; i++) {
      const left = i % 2 === 0;
      pieces.push(
        piece({
          x: left ? -10 : width + 10,
          y: height + 10,
          vx: between(0.1, 0.9) * width * (left ? 1 : -1),
          vy: -up * between(0.6, 1),
          wait: between(0, 0.35),
          rains: false,
        }),
      );
    }
    // Then a shower from above.
    const shower = Math.min(Math.max(Math.round(width / 6), 80), 320);
    for (let i = 0; i < shower; i++) {
      pieces.push(piece({ x: between(0, width), y: -20, vx: between(-40, 40), vy: between(80, 200), wait: between(0.6, BUILD), rains: true }));
    }
    return pieces;
  }

  function start() {
    if (frame || !canvas || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const el = canvas;
    const ctx = el.getContext("2d");
    if (!ctx) return;
    // The top layer, over any window of options already open.
    el.showPopover();
    let pieces = makePieces(innerWidth, innerHeight);
    let last = performance.now();
    const draw = (now: number) => {
      const dt = Math.min(Math.max(now - last, 0) / 1000, 0.05);
      last = now;
      const scale = devicePixelRatio;
      // Bigger pieces in a bigger window.
      const size = Math.max(1, innerHeight / 900);
      const [w, h] = [Math.round(innerWidth * scale), Math.round(innerHeight * scale)];
      if (el.width !== w || el.height !== h) [el.width, el.height] = [w, h];
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, w, h);
      for (const p of pieces) {
        if (p.wait > 0) {
          p.wait -= dt;
          continue;
        }
        // Paper: quick to slow down, then it drifts at its falling speed,
        // which goes by the window's height so that it lasts as long in any.
        p.vx *= Math.exp(-1.1 * dt);
        p.vy += GRAVITY * dt;
        if (p.vy > 0) p.vy = Math.min(p.vy, innerHeight * (0.16 + p.h * 0.012));
        p.flip += p.flipSpeed * dt;
        p.angle += p.spin * dt;
        p.x += (p.vx + Math.sin(p.flip * 0.5) * 35) * dt;
        p.y += p.vy * dt;
        const turn = Math.cos(p.flip);
        ctx.setTransform(scale, 0, 0, scale, p.x * scale, p.y * scale);
        ctx.rotate(p.angle);
        ctx.scale(size, size * turn);
        ctx.globalAlpha = 0.75 + 0.25 * Math.abs(turn);
        ctx.fillStyle = palette[Math.floor(p.shade * palette.length)];
        ctx.fillRect(-p.w / 2, -p.h / 2, p.w, p.h);
      }
      ctx.globalAlpha = 1;
      pieces = pieces.filter((p) => {
        if (p.wait > 0) return on;
        if (p.vy < 0 || p.y < innerHeight + 30) return true;
        if (!on || !p.rains) return false;
        Object.assign(p, { x: between(0, innerWidth), y: -30, vx: between(-40, 40), vy: between(80, 200) });
        return true;
      });
      if (pieces.length) frame = requestAnimationFrame(draw);
      else stop();
    };
    frame = requestAnimationFrame(draw);
  }

  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    if (canvas?.matches(":popover-open")) canvas.hidePopover();
  }

  onDestroy(stop);
</script>

<canvas bind:this={canvas} class:on popover="manual" aria-hidden="true"></canvas>

<style>
  canvas {
    position: fixed;
    inset: 0;
    width: 100vw;
    height: 100vh;
    max-width: none;
    max-height: none;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    pointer-events: none;
    transition: background-color var(--motion) ease-out;
  }
  /* The popup's scrim, here so that the confetti is not dimmed by it. */
  canvas.on {
    background: rgb(0 0 0 / 0.45);
  }
</style>
