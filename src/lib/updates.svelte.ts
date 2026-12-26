// New versions of the app, from src-tauri/src/update.rs. Found on its own
// (unless turned off), installed when the user says so, since that closes
// the app for a moment.

import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "./backend";
import { prefs } from "./prefs.svelte";

const FIRST_MS = 5_000;
const EVERY_MS = 6 * 60 * 60_000;

class Updates {
  /** The version running; empty in a browser. */
  version = $state("");
  /** Whether this copy can update itself. */
  possible = $state(false);
  found: { version: string; notes: string | null } | null = $state(null);
  busy: "checking" | "installing" | null = $state(null);
  error: string | null = $state(null);
  /** A check has finished, so finding nothing means up to date. */
  checked = $state(false);
  #started = false;

  async start() {
    if (this.#started || !isTauri) return;
    this.#started = true;
    const v = await invoke<{ version: string; updates: boolean }>("update_version");
    this.version = v.version;
    this.possible = v.updates;
    if (!v.updates) return;
    // Quietly: being offline is no reason for a message nobody asked for.
    const look = () => prefs.checkUpdates && !this.found && this.check(true);
    setTimeout(look, FIRST_MS);
    setInterval(look, EVERY_MS);
  }

  async check(quiet = false) {
    if (this.busy) return;
    this.busy = "checking";
    this.error = null;
    try {
      this.found = await invoke("update_check");
      this.checked = true;
    } catch (e) {
      if (!quiet) this.error = String(e);
    }
    this.busy = null;
  }

  /** Closes the app when it works; the new version opens by itself. */
  async install() {
    if (this.busy || !this.found) return;
    this.busy = "installing";
    this.error = null;
    try {
      await invoke("update_install");
    } catch (e) {
      this.error = String(e);
    }
    this.busy = null;
  }
}

export const updates = new Updates();
