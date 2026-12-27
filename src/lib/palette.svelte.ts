// The logic and item colors: the theme's default, or a set made for one kind
// of colorblindness. A per-machine display choice, kept in localStorage like
// the pin options; theme.css switches on the root's data-palette.

const KEY = "brigantine.palette";

export const PALETTES = [
  { value: "default", label: "Off" },
  { value: "protan", label: "Protanopia (red)" },
  { value: "deutan", label: "Deuteranopia (green)" },
  { value: "tritan", label: "Tritanopia (blue-yellow)" },
  { value: "mono", label: "Achromatopsia (no color)" },
] as const;
export type PaletteId = (typeof PALETTES)[number]["value"];

function stored(): PaletteId {
  const s = localStorage.getItem(KEY);
  // Before there was a choice, the one set was for red and green.
  if (s === "colorblind") return "deutan";
  return PALETTES.find((p) => p.value === s)?.value ?? "default";
}

class Palette {
  current: PaletteId = $state(stored());

  constructor() {
    this.apply();
  }

  set(id: PaletteId) {
    this.current = id;
    localStorage.setItem(KEY, id);
    this.apply();
  }

  private apply() {
    if (this.current !== "default") document.documentElement.dataset.palette = this.current;
    else delete document.documentElement.dataset.palette;
  }
}

export const palette = new Palette();
