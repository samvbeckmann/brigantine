// Which checks the map's popups list, as In Logic's filter. Everything by
// default, so a popup is never empty unless asked; remembered, and the same
// for every map view.

import type { StateKind } from "../ui/StateIcon.svelte";

const KEY = "brigantine.map.popupFilter";
type Filter = { breaks: boolean; out: boolean; skipped: boolean; checked: boolean };

function load(): Filter {
  const all = { breaks: true, out: true, skipped: true, checked: true };
  try {
    return { ...all, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return all;
  }
}

class PopupFilter {
  on: Filter = $state(load());

  set(key: keyof Filter, on: boolean) {
    this.on[key] = on;
    localStorage.setItem(KEY, JSON.stringify(this.on));
  }

  /** Whether it lets checks in a state through. */
  lists(kind: StateKind): boolean {
    if (kind === "skipped") return this.on.skipped;
    if (kind === "done") return this.on.checked;
    if (kind === "break") return this.on.breaks;
    if (kind === "out") return this.on.out;
    return true;
  }
}

export const popupFilter = new PopupFilter();
