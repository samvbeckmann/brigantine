// Mirrors of src-tauri/src/ut.rs.

import type { SlotId } from "../ap/types";

export type BridgeInstall = "missing" | "outdated" | "current";
export type RunState = "stopped" | "starting" | "ready" | "failed";

export interface UtStatus {
  ap_dir: string | null;
  ut_installed: boolean;
  bridge: BridgeInstall;
  state: RunState;
  error: string | null;
  ap_version: string | null;
  ut_version: string | null;
}

export interface UtLocation {
  id: number;
  name: string;
  region: string;
  glitched: boolean;
  hinted: boolean;
  excluded: boolean;
}

export interface SlotLogic {
  slot: SlotId;
  ok: boolean;
  error: string | null;
  detail: string | null;
  needs_yaml: boolean;
  locations: UtLocation[];
  events: string[];
  regions: string[];
  unconnected: [string, string][];
  messages: string[];
}

export interface UtSnapshot {
  status: UtStatus;
  slots: Record<string, SlotLogic>;
}
