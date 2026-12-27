// The admin page's side of the relay's /v1/admin routes.

import type { RelayPlayer } from "../lib/relay/store.svelte";

export interface Status {
  state: "idle" | "paused" | "failed" | "connecting" | "following" | "sleeping" | "reconnecting";
  error?: string;
}

export interface DiscordLink {
  user_id: string;
  tag: boolean;
}

/** Someone on Discord the relay remembers. */
export interface Person {
  user_id: string;
  name: string;
}

export type Player = RelayPlayer & { online: boolean; discord: DiscordLink | null; logic_error: string | null };

export interface AdminState {
  status: Status;
  target: { address: string; slot: string | null; has_password: boolean; paused: boolean } | null;
  room: { id: number; source: string; seed: string; created: number; last_seen: number | null; link: string | null; has_link: boolean } | null;
  players: Player[];
  logic: { state: "stopped" | "starting" | "ready" | "failed"; error: string | null; ap_dir: string | null; ap_version: string | null; ut_version: string | null; ut_installed: boolean } | null;
  settings: { webhook: string | null; post_logic: boolean; post_goals: boolean; chat: boolean; keep_days: number };
  people: Person[];
  env_password: boolean;
  version: string;
  now: number;
}

export interface ArchivedRoom {
  id: number;
  source: string;
  seed: string;
  created: number;
  archived: number;
  /** When all but its graph and stats was deleted. */
  trimmed: number | null;
  link: string | null;
  has_link: boolean;
  players: RelayPlayer[];
}

/** The relay said no, in words for the person. */
export class Refused extends Error {}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
  const raw = body instanceof Blob;
  let r: Response;
  try {
    r = await fetch(`/v1/admin/${path}`, {
      method,
      headers: { "X-Brigantine": "admin", ...(body !== undefined && !raw ? { "Content-Type": "application/json" } : {}) },
      body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
    });
  } catch {
    throw new Refused("Can't reach the relay.");
  }
  if (r.status === 401) admin.signedIn = false;
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Refused(data.error ?? `The relay answered with status ${r.status}.`);
  return data as T;
}

class Admin {
  /** null until asked. */
  signedIn: boolean | null = $state(null);
  hasPassword = $state(true);
  state: AdminState | null = $state.raw(null);
  /** The relay can't be reached right now. */
  lost = $state(false);

  async start() {
    const s = await call<{ signed_in: boolean; has_password: boolean }>("GET", "session");
    this.hasPassword = s.has_password;
    this.signedIn = s.signed_in;
  }

  async refresh() {
    try {
      this.state = await call<AdminState>("GET", "state");
      this.lost = false;
    } catch {
      this.lost = this.signedIn === true;
    }
  }

  get<T>(path: string) {
    return call<T>("GET", path);
  }

  /** Does something, then shows its effect. */
  async act<T = unknown>(method: "POST" | "PUT" | "DELETE", path: string, body?: unknown): Promise<T> {
    const r = await call<T>(method, path, body);
    if (this.signedIn) await this.refresh();
    return r;
  }

  async enter(path: "login" | "setup", body: unknown) {
    await call("POST", path, body);
    this.hasPassword = true;
    this.signedIn = true;
    await this.refresh();
  }

  async leave() {
    await call("POST", "logout");
    this.signedIn = false;
    this.state = null;
  }
}

export const admin = new Admin();

export function ago(t: number | null, now: number): string {
  if (!t) return "never";
  const m = Math.round(Math.max(now - t, 0) / 60_000);
  if (m < 1) return "just now";
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  return h < 48 ? `${h} h ago` : `${Math.round(h / 24)} days ago`;
}
