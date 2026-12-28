// The loaded pack and its tracker state, shared by the map and item panels.

import type { PackChoice } from "../backend";
import { ap } from "../ap/store.svelte";
import { HINT_STATUS } from "../ap/types";
import { packClient } from "./client";
import { Shared } from "../shared.svelte";
import { skips } from "../skips.svelte";
import { Highlight, Level, type DynState, type ItemState, type Levels, type Library, type LayoutNode, type LogicInfo, type LogicSource, type LuaItemLook, type PackView, type Pin, type PackLocationLevels, type SectionLocations } from "./types";

export interface IndexedPin {
  pin: Pin;
  /** Index in `PackView.pins`, for its logic level. */
  index: number;
}

/** PopTracker's highlight for each hint status. */
const HINT_HIGHLIGHT: Record<number, number> = {
  [HINT_STATUS.no_priority]: Highlight.NoPriority,
  [HINT_STATUS.avoid]: Highlight.Avoid,
  [HINT_STATUS.priority]: Highlight.Priority,
};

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
  /** The pack being loaded, when it is one from the library. */
  loadingName: string | null = $state(null);
  error: string | null = $state(null);
  private listening = false;

  readonly #sectionLocs = new Shared<SectionLocations>(() => {
    void this.sections; // again when checks come in
    // A pack that counts too few checks in a section does not change when a
    // later one comes in, but this does.
    void ap.connected.find((s) => s.id === this.bound)?.checked;
    const n = this.view?.sections.length ?? 0;
    return this.bound && n ? packClient.sectionLocations([...Array(n).keys()]) : null;
  });
  readonly #rated = new Shared<PackLocationLevels>(() => {
    // Again whenever the pack's state changes.
    void [this.levels, this.items, this.sections, this.highlights];
    void ap.connected.find((s) => s.id === this.bound)?.checked;
    return this.bound ? packClient.locationLevels() : null;
  });

  /** The tracked slot's AP locations behind every section, while something
   *  uses them (`useSectionLocs`). */
  get sectionLocs(): SectionLocations | null {
    return this.#sectionLocs.value;
  }
  /** The tracked slot's unchecked locations as the pack's own rules rate
   *  them, while something uses them (`useRated`). */
  get rated(): PackLocationLevels | null {
    const r = this.#rated.value;
    return r && r.slot === this.bound ? r : null;
  }
  /** Keeps `sectionLocs` current, for an effect to return. */
  useSectionLocs() {
    return this.#sectionLocs.use();
  }
  /** Keeps `rated` current, for an effect to return. */
  useRated() {
    return this.#rated.use();
  }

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
    this.loadingName = this.library?.packs.find((p) => p.path === path)?.name ?? null;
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

  /** A section's checks, when the room has more of them than the pack counts
   *  (Stardew's gives each Traveling Merchant day one, though a day can have
   *  several); else null, and the pack's count is right. */
  #undercounted(i: number) {
    const sl = this.sectionLocs;
    const n = this.view?.sections[i]?.item_count ?? 0;
    if (!n || !sl || sl.slot == null || sl.slot !== this.bound) return null;
    const locs = sl.sections[String(i)] ?? [];
    return locs.length > n ? locs : null;
  }

  /** How many checks a section has. */
  sectionTotal(i: number): number {
    return this.#undercounted(i)?.length ?? this.view?.sections[i]?.item_count ?? 0;
  }

  /** How many of them are left. */
  sectionLeft(i: number): number {
    return this.#undercounted(i)?.filter((l) => !l.checked).length ?? this.sections[i] ?? 0;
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
    return this.sectionLeft(i) === 0;
  }

  /** Unchecked checks of a section that the user skipped. */
  sectionSkips(i: number): number {
    const sl = this.sectionLocs;
    if (!sl || sl.slot == null) return 0;
    let n = 0;
    for (const l of sl.sections[String(i)] ?? []) if (!l.checked && skips.has(sl.slot, l.id)) n++;
    return n;
  }

  /** Whether every check left in a section is skipped. */
  sectionSkipped(i: number): boolean {
    const sl = this.sectionLocs;
    if (!sl || sl.slot == null || this.sectionDone(i)) return false;
    const open = (sl.sections[String(i)] ?? []).filter((l) => !l.checked);
    return open.length > 0 && open.every((l) => skips.has(sl.slot, l.id));
  }

  /** A pin's PopTracker state mask: 1 reachable, 2 unreachable, 4
   *  glitched (sequence break or partly reachable), 8 inspectable; 0 when
   *  everything is done. Same rules as PopTracker's
   *  TrackerView::CalculateLocationState. */
  pinState(pin: Pin): number {
    let mask = 0;
    for (const { own, target } of this.pinSections(pin)) {
      if (!(this.levels.section_visible[own] ?? true)) continue;
      const def = this.view!.sections[target];
      if (def.item_count === 0 && def.hosted_item.length === 0) continue;
      if (this.sectionDone(target) || this.sectionSkipped(target)) continue;
      switch (this.levels.sections[own] ?? Level.Normal) {
        case Level.Normal:
          mask |= 1;
          break;
        case Level.None:
          mask |= 2;
          break;
        case Level.Inspect:
          mask |= 8;
          break;
        default:
          mask |= 4;
      }
    }
    return mask;
  }

  /** Highlights of the tracked slot's open hints, by location id. Many packs
   *  never set `Highlight` themselves. */
  hintedLocs: ReadonlyMap<number, number> = $derived.by(() => {
    const m = new Map<number, number>();
    const slot = ap.connected.find((s) => s.id === this.bound);
    if (!slot) return m;
    for (const h of ap.hints[slot.id] ?? []) {
      if (h.finding_player === slot.slot && !h.found) m.set(h.location_id, HINT_HIGHLIGHT[h.status] ?? Highlight.Unspecified);
    }
    return m;
  });

  /** The highest highlight of each section's hinted locations. */
  #hintedSections: ReadonlyMap<number, number> = $derived.by(() => {
    const m = new Map<number, number>();
    const sl = this.sectionLocs;
    if (!sl || sl.slot !== this.bound || !this.hintedLocs.size) return m;
    for (const [i, locs] of Object.entries(sl.sections)) {
      for (const l of locs) {
        const v = l.checked ? undefined : this.hintedLocs.get(l.id);
        if (v !== undefined) m.set(Number(i), Math.max(v, m.get(Number(i)) ?? v));
      }
    }
    return m;
  });

  /** A section's hint highlight: the pack's own, else from the hints. */
  sectionHighlight(i: number): number {
    return this.highlights[i] || (this.#hintedSections.get(i) ?? Highlight.None);
  }

  /** A pin's hint highlight: the highest of its open sections (PopTracker's
   *  CalculateLocationHighlight), so Avoid shows only when every hinted
   *  open section is Avoid. */
  pinHighlight(pin: Pin): number {
    let h: number | null = null;
    for (const { own, target } of this.pinSections(pin)) {
      if (!(this.levels.section_visible[own] ?? true)) continue;
      if (this.sectionDone(target) || this.sectionSkipped(target)) continue;
      const v = this.sectionHighlight(target);
      if (h === null || v > h) h = v;
    }
    return h ?? Highlight.None;
  }

  /** Checks left under a pin: only the sections it shows, as its color
   *  and popup do (a pack hides the ones a seed does not have). */
  pinRemaining(pin: Pin): number {
    let n = 0;
    for (const { own, target } of this.pinSections(pin)) {
      if (!(this.levels.section_visible[own] ?? true)) continue;
      const def = this.view!.sections[target];
      if (this.sectionSkipped(target)) continue;
      n += def.item_count === 0 ? (this.sectionDone(target) ? 0 : 1) : Math.max(0, this.sectionLeft(target) - this.sectionSkips(target));
    }
    return n;
  }
}

export const pack = new PackStore();
