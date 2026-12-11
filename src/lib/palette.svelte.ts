// The logic color palette: the theme's default, or a colorblind
// friendly one. A per-machine display choice, kept in localStorage like the
// pin options; theme.css switches on the root's data-palette.

const KEY = "brigantine.palette";

class Palette {
  colorblind = $state(localStorage.getItem(KEY) === "colorblind");

  constructor() {
    this.apply();
  }

  set(colorblind: boolean) {
    this.colorblind = colorblind;
    localStorage.setItem(KEY, colorblind ? "colorblind" : "default");
    this.apply();
  }

  private apply() {
    if (this.colorblind) document.documentElement.dataset.palette = "colorblind";
    else delete document.documentElement.dataset.palette;
  }
}

export const palette = new Palette();
