// Turning an item and its state into what to draw: an image, CSS filters for
// PopTracker's `img_mods`, overlay images and a count badge.

import type { ItemDef, ItemState } from "./types";

export interface Layer {
  src: string;
  filter: string;
}

export interface ItemLook {
  layers: Layer[];
  /** Count or stage text drawn over the image. */
  badge: string | null;
  title: string;
}

/**
 * Applies a comma-separated `img_mods` string. Filters build up on the base
 * image; `overlay|path|filters…` adds an image on top with its own filters.
 */
export function applyMods(src: string | null, mods: string | null | undefined, url: (p: string) => string | null): Layer[] {
  const base = src ? url(src) : null;
  const layers: Layer[] = [];
  const filters: string[] = [];
  const overlays: Layer[] = [];
  for (const raw of (mods ?? "").split(",")) {
    const mod = raw.trim();
    if (!mod || mod === "none") continue;
    const [name, ...args] = mod.split("|").map((s) => s.trim());
    if (name === "overlay") {
      const [path, ...ofs] = args;
      const o = path ? url(path) : null;
      if (o) overlays.push({ src: o, filter: ofs.map((f) => filterFor(f, [])).filter(Boolean).join(" ") });
      continue;
    }
    const f = filterFor(name, args);
    if (f) filters.push(f);
  }
  if (base) layers.push({ src: base, filter: filters.join(" ") });
  return layers.concat(overlays);
}

function filterFor(name: string, args: string[]): string {
  switch (name.toLowerCase()) {
    case "@disabled":
    case "grey":
    case "gray":
    case "disable":
      return "saturate(0) brightness(0.67)";
    case "dim":
      return "brightness(0.5)";
    case "brightness":
      return `brightness(${Number(args[0]) || 1})`;
    case "saturation":
      return `saturate(${Number(args[0]) || 0})`;
    case "greyscale":
    case "grayscale":
      return "saturate(0)";
    default:
      return "";
  }
}

/** Mods for the "off" look: explicit ones, else the on-mods plus @disabled. */
function offMods(disabledMods: string | null, mods: string | null): string {
  if (disabledMods !== null) return disabledMods;
  return mods ? `${mods},@disabled` : "@disabled";
}

function plain(
  on: boolean,
  img: string | null,
  mods: string | null,
  disabledImg: string | null,
  disabledMods: string | null,
  url: (p: string) => string | null,
): Layer[] {
  if (on) return applyMods(img, mods, url);
  if (disabledImg) return applyMods(disabledImg, disabledMods ?? "", url);
  return applyMods(img, offMods(disabledMods, mods), url);
}

export function itemLook(
  def: ItemDef,
  st: ItemState | undefined,
  url: (p: string) => string | null,
  /** State of another item by code, for composite and badged items. */
  other: (code: string) => { def: ItemDef; st: ItemState } | undefined,
): ItemLook {
  const s = st ?? { active: false, stage: 0, count: 0 };
  switch (def.kind) {
    case "progressive":
    case "progressive_toggle": {
      const stage = def.stages[Math.min(Math.max(s.stage, 0), def.stages.length - 1)];
      if (!stage) return { layers: plain(s.active, def.img, def.img_mods, def.disabled_img, def.disabled_img_mods, url), badge: null, title: def.name };
      const img = stage.img ?? def.img;
      const layers = plain(s.active, img, stage.img_mods, stage.disabled_img, stage.disabled_img_mods, url);
      const title = s.active && stage.name ? `${def.name}: ${stage.name}` : def.name;
      return { layers, badge: null, title };
    }
    case "consumable": {
      const on = s.count > 0;
      const showCount = on && def.max_quantity !== 1;
      return {
        layers: plain(on, def.img, def.img_mods, def.disabled_img, def.disabled_img_mods, url),
        badge: showCount ? String(s.count) : null,
        title: def.max_quantity > 0 ? `${def.name}: ${s.count}/${def.max_quantity}` : `${def.name}: ${s.count}`,
      };
    }
    case "composite_toggle": {
      const left = def.item_left ? !!other(def.item_left)?.st.active : false;
      const right = def.item_right ? !!other(def.item_right)?.st.active : false;
      const match = def.images.find((im) => im.left === left && im.right === right);
      const layers = match ? applyMods(match.img, match.img_mods, url) : plain(left || right, def.img, def.img_mods, def.disabled_img, def.disabled_img_mods, url);
      return { layers, badge: null, title: def.name };
    }
    case "toggle_badged": {
      const base = def.base_item ? other(def.base_item) : undefined;
      const under = base ? itemLook(base.def, base.st, url, other) : { layers: [], badge: null, title: "" };
      const badge = s.active ? applyMods(def.img, def.img_mods, url) : [];
      return { layers: under.layers.concat(badge), badge: under.badge, title: base ? `${base.def.name} (${def.name})` : def.name };
    }
    case "static":
    case "unknown":
      return { layers: applyMods(def.img, def.img_mods, url), badge: null, title: def.name };
    default:
      return { layers: plain(s.active, def.img, def.img_mods, def.disabled_img, def.disabled_img_mods, url), badge: null, title: def.name };
  }
}

/** PopTracker sizes: 3 is the default 32px, 4 is 48px, 10+ is pixels. */
export function pxSize(v: unknown, fallback = 32): [number, number] {
  const conv = (n: number) => (n >= 10 ? n : n === 4 ? 48 : n === 2 ? 24 : n === 1 ? 16 : 32);
  if (typeof v === "number") return [conv(v), conv(v)];
  if (typeof v === "string") {
    const parts = v.split(",").map((p) => Number(p.trim()));
    if (parts.length >= 2 && parts.every((n) => !Number.isNaN(n))) return [conv(parts[0]), conv(parts[1])];
    if (!Number.isNaN(parts[0])) return [conv(parts[0]), conv(parts[0])];
  }
  return [fallback, fallback];
}

/** `"l,t,r,b"`, `"x,y"` or one number → CSS margin. */
export function cssMargin(v: unknown): string | null {
  if (v === undefined || v === null) return null;
  const parts = String(v)
    .split(",")
    .map((p) => Number(p.trim()))
    .filter((n) => !Number.isNaN(n));
  if (parts.length === 1) return `${parts[0]}px`;
  if (parts.length === 2) return `${parts[1]}px ${parts[0]}px`;
  if (parts.length === 4) return `${parts[1]}px ${parts[2]}px ${parts[3]}px ${parts[0]}px`;
  return null;
}

/** `"h,v"` or one number → [h, v] pixels. */
export function gap(v: unknown, fallback: [number, number]): [number, number] {
  if (v === undefined || v === null) return fallback;
  const parts = String(v)
    .split(",")
    .map((p) => Number(p.trim()));
  if (parts.length >= 2 && !Number.isNaN(parts[0]) && !Number.isNaN(parts[1])) return [parts[0], parts[1]];
  if (!Number.isNaN(parts[0])) return [parts[0], parts[0]];
  return fallback;
}

/** `#RRGGBB` or `#AARRGGBB` → CSS colour. */
export function cssColor(v: unknown): string | null {
  if (typeof v !== "string" || !v.startsWith("#")) return null;
  const hex = v.slice(1);
  if (hex.length === 8) {
    const a = parseInt(hex.slice(0, 2), 16) / 255;
    const r = parseInt(hex.slice(2, 4), 16);
    const g = parseInt(hex.slice(4, 6), 16);
    const b = parseInt(hex.slice(6, 8), 16);
    return `rgba(${r}, ${g}, ${b}, ${a.toFixed(3)})`;
  }
  return v;
}
