// Walking PopTracker layout trees: class merging, children, and whether a
// subtree holds items or maps (the item panel and the map panel each show
// only their half of the pack's layout).

import type { LayoutNode } from "./types";

export type Mode = "items" | "maps";

export function resolve(node: unknown, classes: Record<string, LayoutNode>): LayoutNode | null {
  if (!node || typeof node !== "object" || Array.isArray(node)) return null;
  const n = node as LayoutNode;
  const cls = typeof n.class === "string" ? classes[n.class] : undefined;
  return cls ? { ...cls, ...n } : n;
}

function asList(v: unknown): unknown[] {
  if (Array.isArray(v)) return v;
  return v ? [v] : [];
}

/** Child nodes, in order. Tabs contribute their content. */
export function children(n: LayoutNode): unknown[] {
  if (n.type === "tabbed") return asList(n.tabs).map((t) => (t as Record<string, unknown>)?.content);
  return asList(n.content);
}

const memo: Record<Mode, WeakMap<object, boolean>> = { items: new WeakMap(), maps: new WeakMap() };

/** Whether a subtree shows anything for this mode. */
export function contains(
  node: unknown,
  mode: Mode,
  layouts: Record<string, LayoutNode>,
  classes: Record<string, LayoutNode>,
  depth = 0,
): boolean {
  const n = resolve(node, classes);
  if (!n || depth > 40) return false;
  const cached = memo[mode].get(n);
  if (cached !== undefined) return cached;
  let out: boolean;
  switch (n.type) {
    case "item":
    case "itemgrid":
      out = mode === "items";
      break;
    case "map":
      out = mode === "maps";
      break;
    case "text":
    case "canvas":
      out = mode === "items";
      break;
    case "layout":
      out = contains(layouts[String(n.key)], mode, layouts, classes, depth + 1);
      break;
    default:
      out = children(n).some((c) => contains(c, mode, layouts, classes, depth + 1));
  }
  memo[mode].set(n, out);
  return out;
}

/** Every map name a subtree shows (a `map` node without `maps` shows all). */
export function mapsIn(
  node: unknown,
  layouts: Record<string, LayoutNode>,
  classes: Record<string, LayoutNode>,
  all: string[],
  depth = 0,
): string[] {
  const n = resolve(node, classes);
  if (!n || depth > 40) return [];
  if (n.type === "map") return Array.isArray(n.maps) ? (n.maps as string[]) : all;
  if (n.type === "layout") return mapsIn(layouts[String(n.key)], layouts, classes, all, depth + 1);
  return children(n).flatMap((c) => mapsIn(c, layouts, classes, all, depth + 1));
}
