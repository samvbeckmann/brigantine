// The loaded pack and its tracker state, shared by the map and item panels.

import type { PackChoice } from "../backend";
import { packClient } from "./client";
import type { Changes, ItemState, Library, LayoutNode, MouseButton, PackView, Pin } from "./types";

/** How a pin looks without logic: done, partly done or not started. */
export type PinStatus = "open" | "partial" | "cleared";

class PackStore {
  library: Library | null = $state(null);
  /** The loaded pack's static data. Not deeply reactive: it never changes. */
  view: PackView | null = $state.raw(null);
  items: ItemState[] = $state([]);
  sections: number[] = $state([]);
  loading = $state(false);
  error: string | null = $state(null);

  /** Item index by code, then by name. */
  private byCode = $derived.by(() => {
    const m = new Map<string, number>();
    const v = this.view;
    if (!v) return m;
    v.items.forEach((it, i) => {
      for (const c of it.codes) if (!m.has(c)) m.set(c, i);
      for (const st of it.stages) for (const c of st.codes) if (!m.has(c)) m.set(c, i);
    });
    v.items.forEach((it, i) => {
      if (!m.has(it.name)) m.set(it.name, i);
    });
    return m;
  });

  pinsByMap = $derived.by(() => {
    const m = new Map<string, Pin[]>();
    for (const p of this.view?.pins ?? []) {
      const list = m.get(p.map);
      if (list) list.push(p);
      else m.set(p.map, [p]);
    }
    return m;
  });

  /** The layout the pack shows by default. */
  rootLayout = $derived.by((): LayoutNode | null => {
    const l = this.view?.layouts;
    if (!l) return null;
    return l.tracker_default ?? l.tracker_horizontal ?? l.tracker_vertical ?? null;
  });

  findItem(code: string): number | undefined {
    return this.byCode.get(code);
  }

  url(path: string | null | undefined): string | null {
    if (!path || !this.view) return null;
    return packClient.imageUrl(this.view.generation, path);
  }

  async refreshLibrary() {
    try {
      this.library = await packClient.library();
    } catch (e) {
      this.error = String(e);
    }
  }

  private setView(v: PackView | null) {
    this.view = v;
    this.items = v ? v.state.items : [];
    this.sections = v ? v.state.sections : [];
  }

  /** Shows the profile's pack: reuses the one the backend already has
   *  loaded (after a page reload), else opens it, or closes when none. */
  async show(choice: PackChoice | null) {
    this.error = null;
    if (!choice) {
      await packClient.close();
      this.setView(null);
      return;
    }
    const cur = await packClient.current();
    if (cur && cur.info.path === choice.path && cur.variant === choice.variant) {
      this.setView(cur);
      return;
    }
    await this.open(choice.path, choice.variant);
  }

  /** Loads a pack; returns the choice to save, or null on failure. */
  async open(path: string, variant: string): Promise<PackChoice | null> {
    this.loading = true;
    this.error = null;
    try {
      const v = await packClient.open(path, variant);
      this.setView(v);
      return { path: v.info.path, variant: v.variant };
    } catch (e) {
      this.error = `Could not load pack: ${e}`;
      return null;
    } finally {
      this.loading = false;
    }
  }

  async close() {
    await packClient.close();
    this.setView(null);
  }

  private apply(ch: Changes) {
    for (const [i, st] of ch.items) this.items[i] = st;
    for (const [i, n] of ch.sections) this.sections[i] = n;
  }

  private async act(f: () => Promise<Changes>) {
    try {
      this.apply(await f());
    } catch (e) {
      this.error = String(e);
    }
  }

  clickItem(index: number, button: MouseButton) {
    return this.act(() => packClient.clickItem(index, button));
  }

  setSection(index: number, available: number) {
    return this.act(() => packClient.setSection(index, available));
  }

  toggleHosted(index: number) {
    return this.act(() => packClient.toggleHosted(index));
  }

  async resetMarks() {
    try {
      const st = await packClient.reset();
      this.items = st.items;
      this.sections = st.sections;
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Whether a section is done: no checks left, or its hosted item collected. */
  sectionDone(i: number): boolean {
    const s = this.view?.sections[i];
    if (!s) return false;
    if (s.item_count === 0) {
      const first = s.hosted_item[0];
      const ii = first === undefined ? undefined : this.findItem(first);
      return ii !== undefined && !!this.items[ii]?.active;
    }
    return (this.sections[i] ?? 0) === 0;
  }

  pinStatus(pin: Pin): PinStatus {
    if (pin.sections.length === 0) return "cleared";
    let done = 0;
    let partial = false;
    for (const s of pin.sections) {
      if (this.sectionDone(s)) done++;
      else {
        const def = this.view!.sections[s];
        if (def.item_count > 1 && this.sections[s] < def.item_count) partial = true;
      }
    }
    if (done === pin.sections.length) return "cleared";
    return done > 0 || partial ? "partial" : "open";
  }

  /** Checks left under a pin. */
  pinRemaining(pin: Pin): number {
    let n = 0;
    for (const s of pin.sections) {
      const def = this.view!.sections[s];
      n += def.item_count === 0 ? (this.sectionDone(s) ? 0 : 1) : this.sections[s];
    }
    return n;
  }

  /** Marks every section of a pin done, or undoes all of them when it
   *  already is. */
  async togglePin(pin: Pin) {
    const clear = this.pinStatus(pin) !== "cleared";
    for (const s of pin.sections) {
      const def = this.view!.sections[s];
      if (def.item_count === 0) {
        if (this.sectionDone(s) === clear) continue;
        await this.toggleHosted(s);
      } else {
        await this.setSection(s, clear ? 0 : def.item_count);
      }
    }
  }
}

export const pack = new PackStore();
