// Things a panel can ask of the window around it: the dock mounts panels on
// their own, so they can't be handed these as props.

import type { PackChoice } from "./backend";

class Shell {
  optionsOpen = $state(false);
  /** Opens a pack and remembers it for its game. Set by the page. */
  openPack: (choice: PackChoice) => Promise<void> = async () => {};

  /** Adds packs from their .zip files. Set by PackDrop, which says how it went. */
  addPacks: (files: File[]) => void = () => {};

  /** Puts the cursor in the top bar's server address. */
  focusConnect() {
    document.getElementById("server-address")?.focus();
  }
}

export const shell = new Shell();
