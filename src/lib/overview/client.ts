// The web host's tracker, read through src-tauri/src/webtracker.rs.

import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../backend";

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
