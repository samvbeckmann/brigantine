// Universal Tracker state: the bridge's status and each slot's logic.

import { utClient } from "./client";
import type { SlotLogic, UtStatus } from "./types";

class UtStore {
  status: UtStatus | null = $state.raw(null);
  slots: Record<string, SlotLogic> = $state.raw({});
  error: string | null = $state(null);
  private started = false;

  async start() {
    if (this.started) return;
    this.started = true;
    await utClient.subscribe((s) => this.set(s.status, s.slots));
    const s = await utClient.snapshot();
    this.set(s.status, s.slots);
  }

  private set(status: UtStatus, slots: Record<string, SlotLogic>) {
    this.status = status;
    this.slots = slots;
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
