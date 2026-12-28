// Universal Tracker commands (src-tauri/src/ut.rs) and the `ut-state` event.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../backend";
import { relay } from "../relay/store.svelte";
import type { Explanation, PositionPoint, UtSnapshot } from "./types";

export interface UtClient {
  snapshot(): Promise<UtSnapshot>;
  subscribe(f: (s: UtSnapshot) => void): Promise<() => void>;
  installBridge(): Promise<void>;
  start(): Promise<void>;
  stop(): Promise<void>;
  refresh(): Promise<void>;
  /** Slots only the relay follows (relaySlotId, negative) are asked of it. */
  explain(slot: number, location: number): Promise<Explanation>;
  /** How many checks one more of an item would put in logic. */
  opens(slot: number, item: string): Promise<number>;
  /** The player's position on one of the pack's maps (by index). */
  position(slot: number, map: number): Promise<PositionPoint[]>;
}

const tauriClient: UtClient = {
  snapshot: () => invoke("ut_snapshot"),
  subscribe: (f) => listen<UtSnapshot>("ut-state", (e) => f(e.payload)),
  installBridge: () => invoke("ut_install_bridge"),
  start: () => invoke("ut_start"),
  stop: () => invoke("ut_stop"),
  refresh: () => invoke("ut_refresh"),
  explain: (slot, location) => (slot < 0 ? relay.explain(slot, location) : invoke("ut_explain", { slot, location })),
  opens: (slot, item) => invoke("ut_opens", { slot, item }),
  position: (slot, map) => invoke("ut_position", { slot, map }),
};

const unsupported = () => Promise.reject(new Error("Universal Tracker needs the desktop app."));
const browserClient: UtClient = {
  snapshot: async () => ({
    status: { ap_dir: null, ut_installed: false, bridge: "missing", state: "stopped", error: null, ap_version: null, ut_version: null },
    slots: {},
    positions: {},
  }),
  subscribe: async () => () => {},
  installBridge: unsupported,
  start: unsupported,
  stop: unsupported,
  refresh: async () => {},
  // The players' page has only the relay to ask.
  explain: (slot, location) => (slot < 0 ? relay.explain(slot, location) : unsupported()),
  opens: unsupported,
  position: async () => [],
};

export const utClient: UtClient = isTauri ? tauriClient : browserClient;
