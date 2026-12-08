// Pack commands (src-tauri/src/pack.rs). Packs are read by the Rust side, so
// in a plain browser there is no pack support; the stand-in reports that.

import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../backend";
import type { Changes, Library, MouseButton, PackView, TrackerState } from "./types";

export interface PackClient {
  library(): Promise<Library>;
  open(path: string, variant: string): Promise<PackView>;
  current(): Promise<PackView | null>;
  close(): Promise<void>;
  clickItem(index: number, button: MouseButton): Promise<Changes>;
  setSection(index: number, available: number): Promise<Changes>;
  toggleHosted(index: number): Promise<Changes>;
  reset(): Promise<TrackerState>;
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
  setSection: (index, available) => invoke("pack_set_section", { index, available }),
  toggleHosted: (index) => invoke("pack_toggle_hosted", { index }),
  reset: () => invoke("pack_reset"),
  imageUrl: (generation, path) => `${base}/${generation}/${path.split("/").map(encodeURIComponent).join("/")}`,
};

const unsupported = () => Promise.reject(new Error("Packs need the desktop app."));
const browserClient: PackClient = {
  library: async () => ({ packs: [], broken: [], dirs: [] }),
  open: unsupported,
  current: async () => null,
  close: async () => {},
  clickItem: unsupported,
  setSection: unsupported,
  toggleHosted: unsupported,
  reset: unsupported,
  imageUrl: () => "",
};

export const packClient: PackClient = isTauri ? tauriClient : browserClient;
