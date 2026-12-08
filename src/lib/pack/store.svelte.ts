// The loaded pack and its tracker state, shared by the map and item panels.

import type { PackChoice } from "../backend";
import { packClient } from "./client";
import { Level, type DynState, type ItemState, type Levels, type Library, type LayoutNode, type LogicInfo, type LogicSource, type LuaItemLook, type MouseButton, type PackView, type Pin } from "./types";

/** How a pin looks without logic: done, partly done or not started. */
export type PinStatus = "open" | "partial" | "cleared";

export interface IndexedPin {
  pin: Pin;
  /** Index in `PackView.pins`, for its logic level. */
  index: number;
}

const noLevels: Levels = { sections: [], section_visible: [], pins: [], pin_visible: [] };

class PackStore {
  library: Library | null = $state(null);
  /** The loaded pack's static data. Not deeply reactive: it never changes. */
  view: PackView | null = $state.raw(null);
  // What changes while tracking, replaced whole by each `pack-state`.
  items: ItemState[] = $state.raw([]);
  sections: number[] = $state.raw([]);
  badges: (string | null)[] = $state.raw([]);
  highlights: number[] = $state.raw([]);
  levels: Levels = $state.raw(noLevels);
  luaItems: LuaItemLook[] = $state.raw([]);
  luaCodes: Record<string, number> = $state.raw({});
  choice: number | null = $state(null);
  bound: number | null = $state(null);
  logic: LogicInfo | null = $state.raw(null);
  /** The last `Tracker:UiHint("ActivateTab", …)`; seq makes repeats count. */
  tabHint: { name: string; seq: number } | null = $state(null);
  /** Whether pack scripts may switch tabs (PopTracker's auto-tab). */
  autoTab = $state(localStorage.getItem("brigantine.autoTab") !== "false");
  /** Whether pins show how many checks are left on them. */
  showCounts = $state(localStorage.getItem("brigantine.pinCounts") === "true");
  loading = $state(false);
  error: string | null = $state(null);
  private listening = false;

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
    const m = new Map<string, IndexedPin[]>();
    (this.view?.pins ?? []).forEach((pin, index) => {
      const list = m.get(pin.map);
      if (list) list.push({ pin, index });
      else m.set(pin.map, [{ pin, index }]);
    });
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

  /** Lua item index for a layout code no JSON item provides. */
  findLuaItem(code: string): number | undefined {
    return this.luaCodes[code];
  }

  /** Subscribes to backend pack events; safe to call more than once. */
  async listen() {
    if (this.listening) return;
    this.listening = true;
    await packClient.onState((d) => {
      if (d.generation === this.view?.generation) this.setDynamic(d);
    });
    let seq = 0;
    await packClient.onHint((h) => {
      if (h.name === "ActivateTab" && this.autoTab) this.tabHint = { name: h.value, seq: ++seq };
    });
  }

  private setDynamic(d: DynState | null) {
    this.items = d?.items ?? [];
    this.sections = d?.sections ?? [];
    this.badges = d?.badges ?? [];
    this.highlights = d?.highlights ?? [];
    this.levels = d?.levels ?? noLevels;
    this.luaItems = d?.lua_items ?? [];
    this.luaCodes = d?.lua_codes ?? {};
    this.choice = d?.choice ?? null;
    this.bound = d?.bound ?? null;
    this.logic = d?.logic ?? null;
  }

  private setView(v: PackView | null) {
    this.view = v;
    this.setDynamic(v?.dynamic ?? null);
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

  private async act(f: () => Promise<void>) {
    try {
      await f();
    } catch (e) {
      this.error = String(e);
    }
  }

  clickItem(index: number, button: MouseButton) {
    return this.act(() => packClient.clickItem(index, button));
  }

  clickLuaItem(index: number, button: MouseButton) {
    return this.act(() => packClient.clickLuaItem(index, button));
  }

  bind(slot: number | null) {
    return this.act(() => packClient.bind(slot));
  }

  setShowCounts(on: boolean) {
    this.showCounts = on;
    localStorage.setItem("brigantine.pinCounts", String(on));
  }

  setAutoTab(on: boolean) {
    this.autoTab = on;
    localStorage.setItem("brigantine.autoTab", String(on));
  }

  setLogic(source: LogicSource) {
    return this.act(() => packClient.setLogic(source));
  }

  setSection(index: number, available: number) {
    return this.act(() => packClient.setSection(index, available));
  }

  toggleHosted(index: number) {
    return this.act(() => packClient.toggleHosted(index));
  }

  resetMarks() {
    return this.act(() => packClient.reset());
  }

  /** A pin's colour level; Cleared when nothing is left. */
  pinLevel(index: number): number {
    return this.levels.pins[index] ?? Level.Normal;
  }

  pinVisible(index: number): boolean {
    return this.levels.pin_visible[index] ?? true;
  }

  /** The sections a pin shows: (own section, the one it tracks) pairs, the
   *  hidden ones left out. */
  pinSections(pin: Pin): { own: number; target: number }[] {
    const out = pin.own.map((o, i) => ({ own: o, target: pin.sections[i] }));
    const shown = out.filter((p) => this.levels.section_visible[p.own] ?? true);
    return shown.length ? shown : out;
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
  /** Whether a section of the pin that is not done yet has been hinted. */
  pinHinted(pin: Pin): boolean {
    return pin.sections.some((s) => (this.highlights[s] ?? 0) > 0 && !this.sectionDone(s));
  }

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
