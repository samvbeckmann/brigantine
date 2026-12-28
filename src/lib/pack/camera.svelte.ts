// The map's view: zoom and offset, moved by the wheel, dragging, or a glide.

const easeOut = (p: number) => 1 - (1 - p) ** 3;
const easeInOut = (p: number) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2);
/** How far in following the player zooms, relative to the whole map fitting. */
const FOLLOW_ZOOM = 3;

export interface Point {
  x: number;
  y: number;
}

export class Camera {
  /** The element the map is seen through. */
  box: HTMLElement | undefined = $state();
  /** The map image's size: 0 until it has loaded, -1 when it can't be. */
  natW = $state(0);
  natH = $state(0);
  /** Zoom, and the map's corner in the box. */
  k = $state(1);
  tx = $state(0);
  ty = $state(0);
  /** Until the user pans or zooms, the map refits when the panel resizes. */
  fitted = true;
  /** Following's zoom-in is running: the player's moves wait for it. */
  zooming = false;
  /** A running glide's frame, so a new move or a drag can cancel it. */
  #glide = 0;
  #drag: { x: number; y: number; tx: number; ty: number; moved: boolean } | null = null;

  /** The zoom at which the whole map fits. */
  #fitZoom() {
    return Math.min(this.box!.clientWidth / this.natW, this.box!.clientHeight / this.natH) || 1;
  }

  fit() {
    if (!this.box || !this.natW || !this.natH) return;
    this.stop();
    this.k = this.#fitZoom();
    this.tx = (this.box.clientWidth - this.natW * this.k) / 2;
    this.ty = (this.box.clientHeight - this.natH * this.k) / 2;
    this.fitted = true;
  }

  /** Ends a running glide where it is. */
  stop() {
    cancelAnimationFrame(this.#glide);
    this.zooming = false;
  }

  /** Centers the view on a map point; `animate` glides there, moving the
   *  map and its badges together. */
  centerOn(at: Point, animate = false) {
    if (!this.box) return;
    const { clientWidth: w, clientHeight: h } = this.box;
    this.#viewTo(this.k, w / 2 - at.x * this.k, h / 2 - at.y * this.k, animate ? 400 : 0, easeOut);
  }

  /** Zooms in to following's level around the player, or the middle of the
   *  view while they are not on this map; `animate` eases in and out. */
  followTo(at: Point | undefined, animate = false) {
    if (!this.box || this.natW <= 0 || !this.box.clientWidth) return;
    const nk = Math.max(this.k, this.#fitZoom() * FOLLOW_ZOOM);
    const [w, h] = [this.box.clientWidth / 2, this.box.clientHeight / 2];
    const { x, y } = at ?? { x: (w - this.tx) / this.k, y: (h - this.ty) / this.k };
    this.#viewTo(nk, w - x * nk, h - y * nk, animate ? 600 : 0, easeInOut, animate);
  }

  /** Following's zoom at once, for a map that just loaded. */
  followZoom() {
    if (this.box) this.k = this.#fitZoom() * FOLLOW_ZOOM;
  }

  /** Moves the view to a zoom and offset, over `ms` if given. Zoom and
   *  offset ease together in screen space, so the map, pins and badges
   *  all move as one. */
  #viewTo(nk: number, nx: number, ny: number, ms: number, ease: (p: number) => number, zoom = false) {
    this.stop();
    this.zooming = zoom;
    this.fitted = false;
    if (!ms || matchMedia("(prefers-reduced-motion: reduce)").matches) {
      [this.k, this.tx, this.ty] = [nk, nx, ny];
      this.zooming = false;
      return;
    }
    const [sk, sx, sy] = [this.k, this.tx, this.ty];
    const t0 = performance.now();
    const step = (t: number) => {
      const p = Math.min(1, (t - t0) / ms);
      const e = ease(p);
      // Zoom eases by ratio, so it feels even at every scale; the offset
      // follows so the target point slides steadily to the center.
      const kk = sk * (nk / sk) ** e;
      const f = nk === sk ? e : (kk - sk) / (nk - sk);
      this.k = kk;
      this.tx = sx + (nx - sx) * f;
      this.ty = sy + (ny - sy) * f;
      if (p < 1) this.#glide = requestAnimationFrame(step);
      else this.zooming = false;
    };
    this.#glide = requestAnimationFrame(step);
  }

  /** Zooms around the cursor, or around the middle when `centered`. */
  wheel(e: WheelEvent, centered: boolean) {
    this.stop();
    if (!this.box) return;
    const r = this.box.getBoundingClientRect();
    const mx = centered ? this.box.clientWidth / 2 : e.clientX - r.left;
    const my = centered ? this.box.clientHeight / 2 : e.clientY - r.top;
    const nk = Math.min(Math.max(this.k * Math.exp(-e.deltaY * 0.0015), 0.05), 20);
    this.tx = mx - ((mx - this.tx) * nk) / this.k;
    this.ty = my - ((my - this.ty) * nk) / this.k;
    this.k = nk;
    this.fitted = false;
  }

  grab(e: PointerEvent) {
    this.stop();
    this.#drag = { x: e.clientX, y: e.clientY, tx: this.tx, ty: this.ty, moved: false };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }

  /** Pans with a drag; returns whether it did. */
  drag(e: PointerEvent): boolean {
    const d = this.#drag;
    if (!d) return false;
    // A release outside the window can go unreported: no button held
    // means the drag is over.
    if (e.buttons === 0) {
      this.#drag = null;
      return false;
    }
    const dx = e.clientX - d.x;
    const dy = e.clientY - d.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
    if (!d.moved) return false;
    this.tx = d.tx + dx;
    this.ty = d.ty + dy;
    this.fitted = false;
    return true;
  }

  /** Ends a drag; returns whether it was a click instead. */
  release(): boolean {
    const click = !!this.#drag && !this.#drag.moved;
    this.#drag = null;
    return click;
  }
}
