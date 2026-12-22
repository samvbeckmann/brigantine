// Small display preferences kept in this browser profile (localStorage),
// like the palette: they change how the app looks, not what it tracks.

const KEY = "brigantine.prefs";

interface Stored {
  askHints?: boolean;
  announceLogic?: boolean;
}

class Prefs {
  /** Offer "Ask for a hint" on expanded checks. Off unless turned on. */
  askHints = $state(false);
  /** Say in the room's chat how many checks a pickup put in logic. */
  announceLogic = $state(true);

  constructor() {
    try {
      const s: Stored = JSON.parse(localStorage.getItem(KEY) ?? "{}");
      if (typeof s.askHints === "boolean") this.askHints = s.askHints;
      if (typeof s.announceLogic === "boolean") this.announceLogic = s.announceLogic;
    } catch {
      // Unreadable: keep the defaults.
    }
  }

  setAskHints(on: boolean) {
    this.askHints = on;
    this.save();
  }

  setAnnounceLogic(on: boolean) {
    this.announceLogic = on;
    this.save();
  }

  private save() {
    localStorage.setItem(KEY, JSON.stringify({ askHints: this.askHints, announceLogic: this.announceLogic } satisfies Stored));
  }
}

export const prefs = new Prefs();
