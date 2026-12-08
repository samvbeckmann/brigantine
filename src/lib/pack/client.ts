// Pack commands (src-tauri/src/pack.rs). Packs are read by the Rust side, so
// in a plain browser there is no pack support; the stand-in reports that.
// Changes come back as `pack-state` events rather than command results.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../backend";
import type { DynState, Library, LogicSource, MouseButton, PackView, SectionLocations } from "./types";

export interface UiHint {
  name: string;
  value: string;
}

export interface PackClient {
  library(): Promise<Library>;
  open(path: string, variant: string): Promise<PackView>;
  current(): Promise<PackView | null>;
  close(): Promise<void>;
  clickItem(index: number, button: MouseButton): Promise<void>;
  clickLuaItem(index: number, button: MouseButton): Promise<void>;
  setSection(index: number, available: number): Promise<void>;
  toggleHosted(index: number): Promise<void>;
  reset(): Promise<void>;
  /** Picks the Archipelago slot to track; null follows the pack's game. */
  bind(slot: number | null): Promise<void>;
  /** Picks where pin colours come from. */
  setLogic(source: LogicSource): Promise<void>;
  log(): Promise<string[]>;
  /** The tracked slot's locations behind these sections. */
  sectionLocations(sections: number[]): Promise<SectionLocations>;
  onState(f: (s: DynState) => void): Promise<() => void>;
  onHint(f: (h: UiHint) => void): Promise<() => void>;
  /** URL of a pack image for the load with this generation. */
  imageUrl(generation: number, path: string): string;
}

// WebView2 serves custom schemes as http://<scheme>.localhost; other
// platforms use <scheme>://localhost.
const windows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
const base = windows ? "http://pack.localhost" : "pack://localhost";

const tauriClient: PackClient = {
  library: () => invoke("pack_library"),
  open: (path, variant) => invoke("pack_open", { path, variant }),
  current: () => invoke("pack_current"),
  close: () => invoke("pack_close"),
  clickItem: (index, button) => invoke("pack_click_item", { index, button }),
  clickLuaItem: (index, button) => invoke("pack_click_lua_item", { index, button }),
  setSection: (index, available) => invoke("pack_set_section", { index, available }),
  toggleHosted: (index) => invoke("pack_toggle_hosted", { index }),
  reset: () => invoke("pack_reset"),
  bind: (slot) => invoke("pack_bind", { slot }),
  setLogic: (source) => invoke("pack_set_logic", { source }),
  log: () => invoke("pack_log"),
  sectionLocations: (sections) => invoke("pack_section_locations", { sections }),
  onState: (f) => listen<DynState>("pack-state", (e) => f(e.payload)),
  onHint: (f) => listen<UiHint>("pack-hint", (e) => f(e.payload)),
  imageUrl: (generation, path) => `${base}/${generation}/${path.split("/").map(encodeURIComponent).join("/")}`,
};

const unsupported = () => Promise.reject(new Error("Packs need the desktop app."));
const browserClient: PackClient = {
  library: async () => ({ packs: [], broken: [], dirs: [] }),
  open: unsupported,
  current: async () => null,
  close: async () => {},
  clickItem: unsupported,
  clickLuaItem: unsupported,
  setSection: unsupported,
  toggleHosted: unsupported,
  reset: unsupported,
  bind: unsupported,
  setLogic: unsupported,
  log: async () => [],
  sectionLocations: async () => ({ slot: null, sections: {} }),
  onState: async () => () => {},
  onHint: async () => () => {},
  imageUrl: () => "",
};

export const packClient: PackClient = isTauri ? tauriClient : browserClient;
