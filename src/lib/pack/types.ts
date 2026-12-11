// Mirrors of the Rust types in crates/brigantine-pack and src-tauri/src/pack.rs.

export interface VariantInfo {
  uid: string;
  display_name: string;
  flags: string[];
}

export interface PackInfo {
  path: string;
  uid: string;
  name: string;
  version: string;
  game_name: string;
  author: string;
  variants: VariantInfo[];
}

export interface Library {
  packs: PackInfo[];
  broken: { path: string; error: string }[];
  dirs: string[];
}

export type ItemKind =
  | "toggle"
  | "static"
  | "progressive"
  | "progressive_toggle"
  | "consumable"
  | "composite_toggle"
  | "toggle_badged"
  | "unknown";

export interface Stage {
  name: string | null;
  img: string | null;
  img_mods: string | null;
  disabled_img: string | null;
  disabled_img_mods: string | null;
  codes: string[];
  inherit_codes: boolean;
}

export interface ItemDef {
  name: string;
  kind: ItemKind;
  codes: string[];
  img: string | null;
  img_mods: string | null;
  disabled_img: string | null;
  disabled_img_mods: string | null;
  stages: Stage[];
  allow_disabled: boolean;
  loop: boolean;
  initial_stage_idx: number;
  initial_active_state: boolean;
  initial_quantity: number;
  min_quantity: number;
  max_quantity: number;
  increment: number;
  decrement: number;
  overlay_background: string | null;
  overlay_font_size: number | null;
  overlay_align: string | null;
  item_left: string | null;
  item_right: string | null;
  images: { left: boolean; right: boolean; img: string | null; img_mods: string | null }[];
  base_item: string | null;
}

export interface MapDef {
  name: string;
  img: string | null;
  location_size: number;
  location_border_thickness: number;
  location_shape: string;
  location_orientation: string | null;
}

export interface MapLocation {
  map: string;
  x: number;
  y: number;
  size: number | null;
  border_thickness: number | null;
  shape: string | null;
}

export interface LocationDef {
  id: string;
  name: string;
  parent: number | null;
  map_locations: MapLocation[];
  sections: number[];
}

export interface SectionDef {
  id: string;
  name: string;
  location: number;
  item_count: number;
  hosted_item: string[];
  clear_as_group: boolean;
  chest_unopened_img: string | null;
  chest_opened_img: string | null;
  ref_to: number | null;
}

export interface Pin {
  location: number;
  map: string;
  x: number;
  y: number;
  size: number | null;
  border_thickness: number | null;
  shape: string | null;
  /** The location's own sections (whose refs resolve)… */
  own: number[];
  /** …and, for each, the section holding its state. */
  sections: number[];
}

export interface ItemState {
  active: boolean;
  stage: number;
  count: number;
}

export interface TrackerState {
  items: ItemState[];
  sections: number[];
}

/** A layout node; its shape is PopTracker's layout JSON. */
export type LayoutNode = Record<string, unknown> & { type?: string };

export interface PackView {
  generation: number;
  info: PackInfo;
  variant: string;
  items: ItemDef[];
  maps: MapDef[];
  locations: LocationDef[];
  sections: SectionDef[];
  pins: Pin[];
  layouts: Record<string, LayoutNode>;
  classes: Record<string, LayoutNode>;
  settings: Record<string, unknown> | null;
  warnings: string[];
  dynamic: DynState;
}

/** PopTracker's accessibility levels. */
export const Level = { None: 0, Partial: 1, Inspect: 3, SequenceBreak: 5, Normal: 6, Cleared: 7 } as const;

/** PopTracker's section highlight, set by pack scripts from AP hint status. */
export const Highlight = { Avoid: -1, None: 0, NoPriority: 1, Unspecified: 2, Priority: 3 } as const;

export interface Levels {
  /** Per section: how reachable it is, not counting whether it is done. */
  sections: number[];
  section_visible: boolean[];
  /** Per pin (in `PackView.pins` order). */
  pins: number[];
  pin_visible: boolean[];
}

/** An item made by pack Lua, as it looks now. */
export interface LuaItemLook {
  name: string;
  img: string | null;
  img_mods: string | null;
  badge: string | null;
}

/** Everything that changes while tracking (the `pack-state` event). */
export interface DynState {
  generation: number;
  items: ItemState[];
  /** Overlay text set by scripts, per item. */
  badges: (string | null)[];
  sections: number[];
  /** Hint highlight per section (PopTracker's Highlight values). */
  highlights: number[];
  levels: Levels;
  lua_items: LuaItemLook[];
  /** Layout code → Lua item index. */
  lua_codes: Record<string, number>;
  /** The slot the user picked to track; null follows the pack's game. */
  choice: number | null;
  /** The slot being tracked now. */
  bound: number | null;
  logic: LogicInfo;
}

/** Where pin colors come from: the pack's rules or Universal Tracker. */
export type LogicSource = "auto" | "pack" | "ut";

export interface LogicInfo {
  /** What the user picked. */
  source: LogicSource;
  /** What is in use now. */
  active: "pack" | "ut";
  /** Whether UT has results for the tracked slot. */
  ut_available: boolean;
  /** Locations the pack maps to its sections (LOCATION_MAPPING). */
  mapped_locations: number;
}

/** An Archipelago location behind a pack section. */
export interface SectionLocation {
  id: number;
  name: string;
  checked: boolean;
}

export interface SectionLocations {
  /** The tracked slot the locations belong to. */
  slot: number | null;
  /** Section index → its locations. */
  sections: Record<string, SectionLocation[]>;
}

/** An item a rule counts: how many the player has, and how many the rule
 *  wants when that could be worked out. */
export interface ItemCount {
  code: string;
  name: string;
  have: number;
  need: number | null;
}

/** One term of a pack rule. */
export interface TermExplain {
  text: string;
  /** "optional" terms only make the check a sequence break when missing. */
  wrap: "plain" | "optional" | "inspect";
  /** The term's own level (see Level). */
  level: number;
  items: ItemCount[];
}

export interface AltExplain {
  level: number;
  terms: TermExplain[];
}

/** The rules of one location (or the section itself) that apply. */
export interface ScopeExplain {
  name: string;
  kind: "location" | "section";
  level: number;
  alts: AltExplain[];
}

/** Why a section has its level under the pack's own rules. */
export interface RuleExplain {
  level: number;
  scopes: ScopeExplain[];
}

/** An unchecked location of the tracked slot, rated by the pack's rules. */
export interface PackLocationLevel {
  id: number;
  name: string;
  /** See Level. */
  level: number;
  /** The section to explain it with. */
  section: number;
  /** The pack location it belongs to. */
  group: string;
  hinted: boolean;
}

export interface PackLocationLevels {
  slot: number | null;
  locations: PackLocationLevel[];
}
