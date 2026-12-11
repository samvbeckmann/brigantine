// The room's web tracker on the web host (archipelago.gg or another), shared
// by every panel. The address is set in the top bar and remembered per seed;
// while one is set it is read every minute.

import { fetchWebTracker, type WebTracker } from "./client";

const REFRESH_MS = 60_000;
const storageKey = (seed: string) => `brigantine.webTracker.${seed}`;

class WebTrackerStore {
  url = $state("");
  data: WebTracker | null = $state(null);
  loading = $state(false);
  error: string | null = $state(null);
  readAt: Date | null = $state(null);

  #seed: string | null = null;
  #timer: ReturnType<typeof setInterval> | null = null;

  /** Switches to the seed now connected (null when none is). */
  follow(seed: string | null) {
    if (seed === this.#seed) return;
    this.#seed = seed;
    this.data = null;
    this.error = null;
    this.readAt = null;
    this.url = seed ? (localStorage.getItem(storageKey(seed)) ?? "") : "";
    this.#schedule();
  }

  setUrl(url: string) {
    url = url.trim();
    if (url === this.url && (this.data || this.loading)) return;
    this.url = url;
    if (this.#seed) {
      if (url) localStorage.setItem(storageKey(this.#seed), url);
      else localStorage.removeItem(storageKey(this.#seed));
    }
    this.data = null;
    this.error = null;
    this.readAt = null;
    this.#schedule();
  }

  async refresh() {
    const url = this.url;
    if (!url) return;
    this.loading = true;
    try {
      const data = await fetchWebTracker(url);
      if (url !== this.url) return;
      this.data = data;
      this.error = null;
      this.readAt = new Date();
    } catch (e) {
      if (url === this.url) this.error = String(e);
    } finally {
      this.loading = false;
    }
  }

  #schedule() {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
    if (!this.url || !this.#seed) return;
    void this.refresh();
    this.#timer = setInterval(() => void this.refresh(), REFRESH_MS);
  }
}

export const webTracker = new WebTrackerStore();
