// Pack commands (src-tauri/src/pack.rs). Packs are read by the Rust side, so
// in a plain browser there is no pack support; the stand-in reports that.
// Changes come back as `pack-state` events rather than command results.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../backend";
import type { DynState, Library, PackInfo, LogicSource, PackLocationLevels, PackView, RuleExplain, SectionLocations } from "./types";

export interface UiHint {
  name: string;
  value: string;
}

export interface PackClient {
  library(): Promise<Library>;
  /** Saves a pack zip into Brigantine's own pack folder. */
  importZip(file: File): Promise<PackInfo>;
  open(path: string, variant: string): Promise<PackView>;
  current(): Promise<PackView | null>;
  close(): Promise<void>;
  /** Picks the Archipelago slot to track; null follows the pack's game. */
  bind(slot: number | null): Promise<void>;
  /** Picks where pin colors come from. */
  setLogic(source: LogicSource): Promise<void>;
  log(): Promise<string[]>;
  /** The tracked slot's locations behind these sections. */
  sectionLocations(sections: number[]): Promise<SectionLocations>;
  /** Why a section has its level under the pack's own rules. */
  explain(section: number): Promise<RuleExplain>;
  /** The tracked slot's unchecked locations, rated by the pack's rules. */
  locationLevels(): Promise<PackLocationLevels>;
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
  importZip: async (file) =>
    invoke("pack_import", new Uint8Array(await file.arrayBuffer()), { headers: { "x-name": encodeURIComponent(file.name) } }),
  open: (path, variant) => invoke("pack_open", { path, variant }),
  current: () => invoke("pack_current"),
  close: () => invoke("pack_close"),
  bind: (slot) => invoke("pack_bind", { slot }),
  setLogic: (source) => invoke("pack_set_logic", { source }),
  log: () => invoke("pack_log"),
  sectionLocations: (sections) => invoke("pack_section_locations", { sections }),
  explain: (section) => invoke("pack_explain", { section }),
  locationLevels: () => invoke("pack_location_levels"),
  onState: (f) => listen<DynState>("pack-state", (e) => f(e.payload)),
  onHint: (f) => listen<UiHint>("pack-hint", (e) => f(e.payload)),
  imageUrl: (generation, path) => `${base}/${generation}/${path.split("/").map(encodeURIComponent).join("/")}`,
};

const unsupported = () => Promise.reject(new Error("Packs need the desktop app."));
const browserClient: PackClient = {
  library: async () => ({ packs: [], broken: [], dirs: [] }),
  importZip: unsupported,
  open: unsupported,
  current: async () => null,
  close: async () => {},
  bind: unsupported,
  setLogic: unsupported,
  log: async () => [],
  sectionLocations: async () => ({ slot: null, sections: {} }),
  explain: unsupported,
  locationLevels: async () => ({ slot: null, locations: [] }),
  onState: async () => () => {},
  onHint: async () => () => {},
  imageUrl: () => "",
};

export const packClient: PackClient = isTauri ? tauriClient : browserClient;
