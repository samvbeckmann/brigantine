// Universal Tracker state: the bridge's status and each slot's logic.

import { utClient } from "./client";
import type { SlotLogic, UtSnapshot, UtStatus } from "./types";

class UtStore {
  status: UtStatus | null = $state.raw(null);
  slots: Record<string, SlotLogic> = $state.raw({});
  /** Slots that show the player's position → a counter bumped on each move. */
  positions: Record<string, number> = $state.raw({});
  error: string | null = $state(null);
  private started = false;

  async start() {
    if (this.started) return;
    this.started = true;
    await utClient.subscribe((s) => this.set(s));
    this.set(await utClient.snapshot());
  }

  private set(s: UtSnapshot) {
    this.status = s.status;
    this.slots = s.slots;
    this.positions = s.positions ?? {};
  }

  private async act(f: () => Promise<void>) {
    try {
      this.error = null;
      await f();
    } catch (e) {
      this.error = String(e);
    }
  }

  installBridge() {
    return this.act(() => utClient.installBridge());
  }

  restart() {
    return this.act(() => utClient.start());
  }

  refresh() {
    return this.act(() => utClient.refresh());
  }
}

export const ut = new UtStore();
