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
  /** Unchecked locations UT can't reach yet. */
  out_of_logic: UtLocation[];
  events: string[];
  regions: string[];
  unconnected: [string, string][];
  messages: string[];
}

/** One JSON message part, as Archipelago's rule explanations use them. */
export interface RulePart {
  type?: string;
  text?: string;
  color?: string;
}

export interface EntranceExplain {
  name: string;
  from: string;
  from_reachable: boolean;
  passes: boolean;
  rule: RulePart[] | null;
}

/** Why a location is or is not in logic (`ut_explain`). */
export interface Explanation {
  name: string;
  in_logic: boolean;
  glitched: boolean;
  /** The world's own explanation of the rule, when it can give one. */
  rule: RulePart[][];
  rule_passes: boolean;
  region: string;
  region_reachable: boolean;
  entrances: EntranceExplain[];
  /** Progression items that would each, alone, put it in logic. */
  unlocks: string[];
  /** False when the search for unlocks ran out of time. */
  unlocks_complete: boolean;
  /** How many progression items the search tried. */
  items_tried: number;
  /** Where the way in is blocked: entrances out of reachable regions whose rule fails. */
  blocked: { name: string; from: string; to: string; rule: RulePart[] | null }[];
}

export interface UtSnapshot {
  status: UtStatus;
  slots: Record<string, SlotLogic>;
}
