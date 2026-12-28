// A table's columns: their widths, which are shown, and in what order.
// Saved per table in the browser's storage.

export interface ColumnDef<K extends string> {
  key: K;
  label: string;
  /** Starting width in pixels. */
  width: number;
  /** Narrowest it can be dragged, in pixels. */
  min?: number;
}

interface Saved {
  order?: string[];
  hidden?: string[];
  widths?: Record<string, number>;
}

const MIN = 48;

export class ColumnLayout<K extends string> {
  order: K[] = $state([]);
  hidden: K[] = $state([]);
  widths: Partial<Record<K, number>> = $state({});
  readonly #storageKey: string;
  readonly defs: ColumnDef<K>[];

  constructor(id: string, defs: ColumnDef<K>[]) {
    this.#storageKey = `brigantine.columns.${id}`;
    this.defs = defs;
    let saved: Saved = {};
    try {
      saved = JSON.parse(localStorage.getItem(this.#storageKey) ?? "{}") ?? {};
    } catch {
      saved = {};
    }
    const known = new Set<string>(defs.map((d) => d.key));
    const order = (saved.order ?? []).filter((k): k is K => known.has(k));
    // Columns added since the layout was saved go after the one they follow here.
    defs.forEach((d, i) => {
      if (!order.includes(d.key)) order.splice(i ? order.indexOf(defs[i - 1].key) + 1 : 0, 0, d.key);
    });
    this.order = order;
    this.hidden = (saved.hidden ?? []).filter((k): k is K => known.has(k));
    for (const [k, w] of Object.entries(saved.widths ?? {})) {
      if (known.has(k) && Number.isFinite(w)) this.widths[k as K] = w;
    }
  }

  def(key: K): ColumnDef<K> {
    return this.defs.find((d) => d.key === key)!;
  }

  width(key: K): number {
    return this.widths[key] ?? this.def(key).width;
  }

  /** The shown columns in order, leaving out any `available` says no to. */
  visible(available: (key: K) => boolean = () => true): ColumnDef<K>[] {
    return this.order.filter((k) => !this.hidden.includes(k) && available(k)).map((k) => this.def(k));
  }

  setWidth(key: K, px: number, save = true) {
    this.widths[key] = Math.round(Math.max(this.def(key).min ?? MIN, px));
    if (save) this.save();
  }

  resetWidth(key: K) {
    delete this.widths[key];
    this.save();
  }

  toggle(key: K) {
    if (this.hidden.includes(key)) this.hidden = this.hidden.filter((k) => k !== key);
    else if (this.hidden.length < this.defs.length - 1) this.hidden = [...this.hidden, key];
    this.save();
  }

  /** Moves a column one place earlier (-1) or later (+1). */
  move(key: K, by: -1 | 1) {
    const i = this.order.indexOf(key);
    const j = i + by;
    if (i < 0 || j < 0 || j >= this.order.length) return;
    const order = [...this.order];
    [order[i], order[j]] = [order[j], order[i]];
    this.order = order;
    this.save();
  }

  reset() {
    this.order = this.defs.map((d) => d.key);
    this.hidden = [];
    this.widths = {};
    this.save();
  }

  /** Total width of the shown columns, for the table's minimum width. */
  total(available?: (key: K) => boolean): number {
    return this.visible(available).reduce((n, d) => n + this.width(d.key), 0);
  }

  save() {
    const saved: Saved = { order: this.order, hidden: this.hidden, widths: this.widths as Record<string, number> };
    localStorage.setItem(this.#storageKey, JSON.stringify(saved));
  }

  /** Drags a column's right edge; double-click puts it back. Call from the
   *  handle's pointerdown. */
  startResize(e: PointerEvent, key: K) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const handle = e.currentTarget as HTMLElement;
    const startX = e.clientX;
    const startW = this.width(key);
    handle.setPointerCapture(e.pointerId);
    document.body.classList.add("col-resizing");
    const move = (ev: PointerEvent) => this.setWidth(key, startW + ev.clientX - startX, false);
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      document.body.classList.remove("col-resizing");
      this.save();
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }
}
