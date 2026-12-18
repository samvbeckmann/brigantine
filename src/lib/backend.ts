// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
//
// Outside Tauri (plain `npm run dev` in a browser) the calls fall back to an
// in-browser stand-in backed by localStorage, so the UI can be worked on
// without building the Rust side.

import { invoke } from "@tauri-apps/api/core";

export interface SavedConnection {
  slot: string;
  auto_connect: boolean;
  /** The user plays this slot, rather than only tracking it. */
  me: boolean;
}

export interface PackChoice {
  path: string;
  variant: string;
}

/** A room connected to before: its address and the slots used there. */
export interface SavedRoom {
  server: string;
  connections: SavedConnection[];
}

export interface Settings {
  ui_scale: number;
  streamer_mode: boolean;
  server: string;
  connections: SavedConnection[];
  pack: PackChoice | null;
  /** Archipelago install for Universal Tracker logic; "" finds it. */
  archipelago_dir: string;
  /** Other rooms connected to before, most recent first. */
  rooms: SavedRoom[];
  /** The pack last opened for each game, keyed by lower-case game name. */
  packs_by_game: Record<string, PackChoice>;
}

export interface ProfileInfo {
  name: string;
  modified: number | null;
}

export interface SessionInfo {
  profile: string;
  profiles: ProfileInfo[];
  settings: Settings;
}

/** Serialized dock layout; its shape belongs to dockview. */
export type Layout = Record<string, unknown>;

export interface Backend {
  getSession(): Promise<SessionInfo>;
  saveSettings(settings: Settings): Promise<void>;
  loadLayout(): Promise<Layout | null>;
  saveLayout(layout: Layout): Promise<void>;
  resetLayout(): Promise<void>;
  createProfile(name: string, forkFrom?: string): Promise<SessionInfo>;
  switchProfile(name: string): Promise<SessionInfo>;
  deleteProfile(name: string): Promise<SessionInfo>;
}

const tauriBackend: Backend = {
  getSession: () => invoke("get_session"),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  loadLayout: () => invoke("load_layout"),
  saveLayout: (layout) => invoke("save_layout", { layout }),
  resetLayout: () => invoke("reset_layout"),
  createProfile: (name, forkFrom) => invoke("create_profile", { name, forkFrom: forkFrom ?? null }),
  switchProfile: (name) => invoke("switch_profile", { name }),
  deleteProfile: (name) => invoke("delete_profile", { name }),
};

export const defaultSettings = (): Settings => ({
  ui_scale: 1,
  streamer_mode: false,
  server: "",
  connections: [],
  pack: null,
  archipelago_dir: "",
  rooms: [],
  packs_by_game: {},
});

/** Browser-only stand-in with the same behavior, for UI development. */
function browserBackend(): Backend {
  const KEY = "brigantine-dev";
  type Store = {
    active: string;
    profiles: Record<string, { settings: Settings; layout: Layout | null; modified: number }>;
  };
  const load = (): Store => {
    const raw = localStorage.getItem(KEY);
    if (raw) return JSON.parse(raw);
    return { active: "default", profiles: { default: { settings: defaultSettings(), layout: null, modified: 0 } } };
  };
  const save = (s: Store) => localStorage.setItem(KEY, JSON.stringify(s));
  const session = (s: Store): SessionInfo => ({
    profile: s.active,
    profiles: Object.entries(s.profiles)
      .map(([name, p]) => ({ name, modified: p.modified }))
      .sort((a, b) => b.modified - a.modified || a.name.localeCompare(b.name)),
    settings: s.profiles[s.active].settings,
  });
  const now = () => Math.floor(Date.now() / 1000);
  const update = (f: (s: Store) => void) => {
    const s = load();
    f(s);
    save(s);
    return s;
  };

  return {
    async getSession() {
      return session(load());
    },
    async saveSettings(settings) {
      update((s) => {
        s.profiles[s.active].settings = settings;
        s.profiles[s.active].modified = now();
      });
    },
    async loadLayout() {
      const s = load();
      return s.profiles[s.active].layout;
    },
    async saveLayout(layout) {
      update((s) => (s.profiles[s.active].layout = layout));
    },
    async resetLayout() {
      update((s) => (s.profiles[s.active].layout = null));
    },
    async createProfile(name, forkFrom) {
      return session(
        update((s) => {
          if (s.profiles[name]) throw new Error(`profile "${name}" already exists`);
          const src = forkFrom ? s.profiles[forkFrom] : undefined;
          s.profiles[name] = {
            settings: src ? structuredClone(src.settings) : defaultSettings(),
            layout: src ? structuredClone(src.layout) : null,
            modified: now(),
          };
        }),
      );
    },
    async switchProfile(name) {
      return session(
        update((s) => {
          if (!s.profiles[name]) throw new Error(`profile "${name}" does not exist`);
          s.active = name;
        }),
      );
    },
    async deleteProfile(name) {
      return session(
        update((s) => {
          if (name === s.active) throw new Error(`cannot delete the active profile "${name}"`);
          delete s.profiles[name];
        }),
      );
    },
  };
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const backend: Backend = isTauri ? tauriBackend : browserBackend();
