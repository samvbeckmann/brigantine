// Archipelago commands (src-tauri/src/ap.rs) and the `ap-event` stream.
// Outside Tauri a scripted demo session stands in, so the panels can be
// developed and checked in a plain browser.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../backend";
import type { SlotId, Snapshot, UiEvent } from "./types";
import { createDemoClient } from "./demo";

export interface ApClient {
  snapshot(): Promise<Snapshot>;
  subscribe(onEvent: (e: UiEvent) => void): Promise<() => void>;
  connect(server: string, slot: string, password: string, me: boolean): Promise<SlotId>;
  /** Marks a slot as the user's own or only tracked; returns a fresh snapshot. */
  setMe(id: SlotId, me: boolean): Promise<Snapshot>;
  disconnect(id: SlotId): Promise<void>;
  reconnect(id: SlotId): Promise<void>;
  /** Moves every slot to this server address and connects them again. */
  setServer(server: string): Promise<void>;
  remove(id: SlotId): Promise<void>;
  say(id: SlotId, text: string): Promise<void>;
  updateHint(id: SlotId, player: number, location: number, status: number): Promise<void>;
}

const tauriClient: ApClient = {
  snapshot: () => invoke("ap_snapshot"),
  subscribe: (onEvent) => listen<UiEvent>("ap-event", (e) => onEvent(e.payload)),
  connect: (server, slot, password, me) => invoke("ap_connect", { server, slot, password, me }),
  setMe: (id, me) => invoke("ap_set_me", { id, me }),
  disconnect: (id) => invoke("ap_disconnect", { id }),
  reconnect: (id) => invoke("ap_reconnect", { id }),
  setServer: (server) => invoke("ap_set_server", { server }),
  remove: (id) => invoke("ap_remove", { id }),
  say: (id, text) => invoke("ap_say", { id, text }),
  updateHint: (id, player, location, status) => invoke("ap_update_hint", { id, player, location, status }),
};

export const apClient: ApClient = isTauri ? tauriClient : createDemoClient();
