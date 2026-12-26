// Small display preferences kept in this browser profile (localStorage),
// like the palette: they change how the app looks, not what it tracks.

const KEY = "brigantine.prefs";

interface Stored {
  askHints?: boolean;
  announceLogic?: boolean;
  checkUpdates?: boolean;
}

class Prefs {
  /** Offer "Ask for a hint" on expanded checks. Off unless turned on. */
  askHints = $state(false);
  /** Say in the room's chat how many checks a pickup put in logic. */
  announceLogic = $state(true);
  /** Look for new versions of the app now and then. */
  checkUpdates = $state(true);

  constructor() {
    try {
      const s: Stored = JSON.parse(localStorage.getItem(KEY) ?? "{}");
      if (typeof s.askHints === "boolean") this.askHints = s.askHints;
      if (typeof s.announceLogic === "boolean") this.announceLogic = s.announceLogic;
      if (typeof s.checkUpdates === "boolean") this.checkUpdates = s.checkUpdates;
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

  setCheckUpdates(on: boolean) {
    this.checkUpdates = on;
    this.save();
  }

  private save() {
    localStorage.setItem(KEY, JSON.stringify({ askHints: this.askHints, announceLogic: this.announceLogic, checkUpdates: this.checkUpdates } satisfies Stored));
  }
}

export const prefs = new Prefs();
