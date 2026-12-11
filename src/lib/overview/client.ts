// The web host's tracker, read through src-tauri/src/webtracker.rs.

import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../backend";
import type { HintView } from "../ap/types";

export interface WebPlayer {
  team: number;
  player: number;
  checks_done: number;
  total: number | null;
  status: number | null;
  last_activity: string | null;
}

export interface WebTracker {
  tracker_url: string;
  players: WebPlayer[];
  /** Every player's hints; none can be updated from here. */
  hints: HintView[];
}

export function fetchWebTracker(url: string): Promise<WebTracker> {
  if (!isTauri) return Promise.reject(new Error("The web tracker needs the desktop app."));
  return invoke("web_tracker", { url });
}

export async function openExternal(url: string) {
  if (!isTauri) {
    window.open(url, "_blank", "noopener");
    return;
  }
  const { openUrl } = await import("@tauri-apps/plugin-opener");
  await openUrl(url);
}

/** Another player's progress from a tracker login to their slot. */
export interface SlotProgress {
  team: number;
  slot: number;
  checked: number;
  total: number;
  /** Why the login failed (a slot password, say); counts are the last known. */
  error: string | null;
}

/** Starts (or refreshes) or stops tracker logins to every other player's slot. */
export function observe(enabled: boolean): Promise<SlotProgress[]> {
  if (!isTauri) return Promise.resolve([]);
  return invoke("ap_observe", { enabled });
}

export async function onProgress(f: (p: SlotProgress) => void): Promise<() => void> {
  if (!isTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<SlotProgress>("ap-progress", (e) => f(e.payload));
}
