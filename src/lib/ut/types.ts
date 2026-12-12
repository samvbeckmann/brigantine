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
  /** Locations already checked. */
  checked: UtLocation[];
  events: string[];
  regions: string[];
  unconnected: [string, string][];
  messages: string[];
  /** Go mode: the goal is in logic ("in"), or reachable with sequence breaks ("break"). */
  goal: "in" | "break" | null;
}

/** One JSON message part, as Archipelago's rule explanations use them. */
export interface RulePart {
  type?: string;
  text?: string;
  color?: string;
}

/** Items that, added to what the slot has, would make a requirement pass. */
export interface Needed {
  name: string;
  /** How many more than the slot has: what it still needs. */
  count: number;
}

/** Why a location is or is not in logic (`ut_explain`), as its requirements:
 *  reaching its region, then its own rule. */
export interface Explanation {
  name: string;
  in_logic: boolean;
  glitched: boolean;
  /** The world's own words for the rule, when it has them. */
  rule: RulePart[][];
  region: string;
  region_in_logic: boolean;
  /** Reachable with sequence breaks (true whenever in logic). */
  region_glitched: boolean;
  /** One set of items that would put the region in logic; null when it is
   *  in logic, or when nothing the seed still holds would. */
  region_needs: Needed[] | null;
  rule_passes: boolean;
  rule_glitched: boolean;
  /** Items the rule names: how many the slot has, and the location that
   *  gives it when that is fixed. `alone`: this one item would pass the rule. */
  rule_items: { name: string; have: number; from: string | null; alone: boolean }[];
  /** Regions the rule names (some rules count the places you can reach). */
  rule_regions: { name: string; in_logic: boolean; glitched: boolean }[];
  /** For a failing rule that names no items: what would pass it. */
  rule_needs: Needed[] | null;
  /** False when the search ran out of time: the sets work, but may not be the smallest. */
  complete: boolean;
}

export interface UtSnapshot {
  status: UtStatus;
  slots: Record<string, SlotLogic>;
  /** Slots whose world shows the player's position → a counter bumped on each move. */
  positions: Record<string, number>;
}

/** Where the player is on one map; `icon` is a path in the pack. */
export interface PositionPoint {
  x: number;
  y: number;
  icon: string;
}
