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
  state: TrackerState;
}

export interface Changes {
  items: [number, ItemState][];
  sections: [number, number][];
}

export type MouseButton = "left" | "right";
