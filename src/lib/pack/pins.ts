// How the map's pins look: shape, size and colors, as PopTracker draws them.

import { Highlight, type MapDef, type Pin } from "./types";

/** A pin's size, border and both together, in map pixels. */
export function pinBox(p: Pin, map: MapDef | undefined) {
  const size = p.size ?? map?.location_size ?? 16;
  const border = p.border_thickness ?? map?.location_border_thickness ?? 1;
  return { size, border, outer: size + 2 * border };
}

export function pinShape(p: Pin, map: MapDef | undefined): string {
  return p.shape ?? map?.location_shape ?? "rect";
}

const CORNER: Record<string, [number, number]> = {
  rect: [1, 0],
  trapezoid: [0.75, 0],
  diamond: [0.75, 0.25],
  triangle: [0.75, 0.5],
};

/** Where a hint dot and count badge sit on a pin shape, as a fraction of its
 *  box: the upper-right corner, or the point of the outline nearest it. */
export function pinCorner(shape: string): [number, number] {
  return CORNER[shape] ?? [1, 0];
}

// PopTracker's default map colors (src/ui/mapwidget.cpp), by the bits of
// the pin state mask from pack.pinState: 1 reachable, 2 unreachable,
// 4 glitched, 8 inspectable.
const STATE_COLORS: Record<number, string> = {
  0: "var(--pin-cleared)",
  1: "var(--pin-normal)",
  2: "var(--pin-none)",
  4: "var(--pin-sequence)",
  8: "var(--pin-inspect)",
};
// Split squares: which state color each triangle takes (top, left,
// bottom, right), as PopTracker's triangleValues.
const TRIANGLES: [number, number, number, number][] = [
  [0, 0, 0, 0], [1, 1, 1, 1], [2, 2, 2, 2], [2, 2, 1, 1],
  [4, 4, 4, 4], [4, 4, 1, 1], [2, 2, 4, 4], [4, 2, 1, 1],
  [8, 8, 8, 8], [8, 8, 1, 1], [2, 2, 8, 8], [8, 2, 1, 1],
  [4, 4, 8, 8], [4, 8, 1, 1], [4, 2, 8, 8], [4, 2, 1, 8],
];

/** A pin's fill: one color, or a triangle for each when it has several. */
export function pinFill(state: number): string {
  const [t, l, b, r] = TRIANGLES[state].map((v) => STATE_COLORS[v]);
  if (t === l && l === b && b === r) return t;
  return `conic-gradient(from -45deg, ${t} 0 25%, ${r} 0 50%, ${b} 0 75%, ${l} 0)`;
}

const HINT_LABEL: Record<number, string> = {
  [Highlight.Avoid]: "Hinted: avoid",
  [Highlight.NoPriority]: "Hinted: no priority",
  [Highlight.Unspecified]: "Hinted",
  [Highlight.Priority]: "Hinted: priority",
};

/** The hint mark for a highlight (see Highlight); null for none. */
export function hintMark(highlight: number | undefined): { color: string; label: string } | null {
  const label = HINT_LABEL[highlight ?? Highlight.None];
  return label ? { color: "var(--hint)", label } : null;
}
