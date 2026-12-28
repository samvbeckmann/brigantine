# Brigantine: Plan

> **This is history.** It is the plan Brigantine was started from in December 2026, kept for the reasoning behind it. Much was built differently since, and some never was. For how things are now, see [DEVELOPMENT.md](DEVELOPMENT.md) and [RELAY.md](RELAY.md).

Name: **Brigantine**. A Windows desktop app that does three things in one window:

1. **Multiworld client**, like Axolotl: separate chat and item feeds, hints table, received items, multiple slots, overview stats.
2. **Map tracker**, like PopTracker: loads existing PopTracker packs and shows their maps, item grids and location pins.
3. **Logic checker**, like Universal Tracker (UT): works out which unchecked locations you can reach with the items you have, using the game's real Archipelago logic.

---

## 1. What I found in the existing tools

### Axolotl (`mooinglemur/axolotl`, MIT, C++ with Dear ImGui)
- About 13.5k lines of C++. Windows are docked with ImGui docking: Chat, Full Feed / Personal Feed, Hints, Received Items, Overview, Checks Graph, Spoiler Sphere Tracker, Tracker.
- Networking is IXWebSocket with automatic reconnect and TLS. It caches the DataPackage on disk. It can connect several slots at once.
- It has profiles (one lock per profile), a streamer mode, and an embedded HTTP server that serves OBS overlays (`/feed`, overview, graph, stats).
- **It is already moving toward our idea.** `LogicManager.cpp` (about 2.2k lines) embeds Lua through sol2. It loads PopTracker packs (`PackStore`), reads their `items.json` and `locations.json`, and runs pack access rules. So far its Tracker window is only a list of unchecked locations; it has no map view and no UT logic yet.
- Takeaway: its UX is the model for the client half. Its code is MIT, so we can read it freely and borrow ideas from it.

### PopTracker (`black-sliver/PopTracker`, **GPL-3.0**, C++ with SDL)
- A pack is a zip or folder containing `manifest.json` (with variants and flags such as `"ap"`), `items.json`, `maps.json`, `locations.json`, `layouts.json` and Lua scripts, all documented in `doc/PACKS.md`.
- **Maps:** each map is an image plus defaults for pin size, shape and border. Locations form a tree. Each location has `map_locations` (map, x, y) and `sections` (`item_count`, `hosted_item`, `ref`).
- **Rules:** `access_rules` is a list of strings: an OR of ANDs, separated by commas. Rule syntax: item `code`, `code:count`, `$luaFunc|arg`, `@Location/Section` (reuses another rule), `^` (returns an accessibility level), `[optional]` (sequence break) and `{...}` (checkable but not collectible). There are also visibility rules.
- **Archipelago autotracking** runs entirely in Lua callbacks: `Archipelago:AddClearHandler`, `AddItemHandler`, `AddLocationHandler`, `AddRetrievedHandler`/`SetNotify`. Each pack's own Lua maps AP item and location IDs onto its item codes and sections.
- To use a pack's logic we have to **implement PopTracker's Lua API** (`Tracker`, `ScriptHost`, `Archipelago`, `AccessibilityLevel`, `ImageReference`, JsonItem/LuaItem) closely enough that real packs run.
- **License:** GPL-3. If we want our app under another license, we must write our own implementation from the published *format docs* and not copy PopTracker's source. Packs are data and are not affected.

### Universal Tracker (`FarisTheAncient/Archipelago`, `worlds/tracker`, MIT, Python)
- UT is an **apworld that runs inside an Archipelago install**. It is not a standalone program.
- **How it works:** it re-runs the Archipelago generator for your slot, from your YAML or, for worlds that support it, from `slot_data` without a YAML (`interpret_slot_data`, `re_gen_passthrough`, `ut_can_gen_without_yaml`). Then for each update it builds a `CollectionState`, collects every received item, sweeps events, and calls `multiworld.get_reachable_locations()`. The result is in-logic locations, glitched or sequence-break locations, events, reachable regions, and unconnected (deferred) entrances.
- **This is the only logic that is correct for every game.** It runs each apworld's real Python rules. The logic cannot be ported to Rust. It has to run in Python, with the same apworld versions the seed was generated with.
- UT also has a map tab that uses **PopTracker pack JSON, but takes all logic from UT**. Worlds opt in with `tracker_world = {...}`: maps and locations files, `poptracker_name_mapping`, an external pack path, auto-tabbing by a data-storage key, and a player-position icon. That is exactly the combination you're asking for, and the integration format already exists. We should support it.
- Known gaps: randomness in YAML options, and entrance randomizer if the world doesn't support deferred entrances. Speed depends on how big the generator run is.

### Archipelago protocol
- WebSocket carrying JSON: `RoomInfo` → `GetDataPackage` → `Connect` → `Connected` (slot_data, checked and missing locations) → `ReceivedItems`, `RoomUpdate`, `PrintJSON`, `Bounced` (DeathLink), plus data storage `Get`/`Set`/`SetNotify` (hints live in `_read_hints_{team}_{slot}`). `LocationScouts` gives hint data. Slots also have a web tracker API (`/api/tracker/<id>`), which Axolotl uses for its overview.
- Rust: the `archipelago_rs` crate (v3.0.1, updated June 2026) already implements the client protocol. We can use it, or write our own thin layer with `tokio-tungstenite` + `serde` if it doesn't fit multi-slot use.

---

## 2. What the app looks like

A dockable, tabbed workspace like Axolotl's, where panels can be dragged, split and tabbed and the layout is saved per profile. Dark theme by default.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ ● archipelago.gg:38281   Slots: [Lemur64 (SM64) ✓] [LemurYacht (Yacht) ✓] [+]│
│ Profile: summer-async ▾      Logic: UT ● ready | Pack: SM64 v2.3   ⚙        │
├────────────────────────────────────────────┬─────────────────────────────────┤
│  MAP  [Bob-omb Battlefield ▾] [Overworld]  │  IN LOGIC (14)    filter: ____  │
│  ┌──────────────────────────────────────┐  │  ▸ Bob-omb Battlefield          │
│  │      (pack map image, pan/zoom)      │  │     ● Big Bob-omb on Summit     │
│  │   🟩 3   🟨 1    🟥 2     🟦 1         │  │     ● Red Coins           [H]   │
│  │      🟩       ⬛ (done)               │  │  ▸ Whomp's Fortress             │
│  │  hover → section popup with chests   │  │     ◐ Shoot into Wild Blue (sb)│
│  └──────────────────────────────────────┘  │  OUT OF LOGIC (31)  ▸           │
│  ITEMS (pack layout grid / AP item list)   │  HINTS FOR ME (3)  ▸           │
│  [Cap][Cap][Cannon][★ 42/120][Key][Key]    │                                 │
├────────────────────────────────────────────┴─────────────────────────────────┤
│ Chat │ Full Feed │ Personal Feed │ Hints │ Received │ Overview │ Spheres      │
│ [21:52] LemurYacht sent Power Star to Lemur64 (Room c-06b Strawberry)         │
│ > _____________________________________________________ [as: Lemur64 ▾] Send │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Pin colors** match PopTracker's defaults and rules (TrackerView::CalculateLocationState): each open section adds green (in logic), red (not in logic), yellow (sequence break or other partial level) or blue (inspectable) to the pin. By default a mixed pin is split into four colored triangles, as in PopTracker; with "Split pin colors" off it takes PopTracker's blended color (orange for some in logic, some not). Gray means done. A badge can show remaining checks. A hinted location glows behind its pin in the hint status color (gold priority, white unspecified, slate blue no priority, red avoid), taking the highest status of its open sections.

**Panels:**
| Panel | Source | Notes |
|---|---|---|
| Map | Pack `maps.json`/`locations.json` | Pan, zoom and fit; auto-switch tab via a pack's or UT's data-storage key; player-position icon |
| Item grid | Pack `layouts.json` + `items.json` | Read-only: filled from the AP connection |
| Logic list | UT or pack logic | Grouped by region, filterable; categories are in logic, sequence break, hinted, excluded, out of logic |
| Chat / Full Feed / Personal Feed | AP `PrintJSON` | Like Axolotl: identity selector, coloring, filters, copy |
| Hints | Data storage hints | Sortable; set hint status; "hint for this location" from the map's context menu |
| Received Items | `ReceivedItems` | Collapsed counts, per slot |
| Overview / Checks Graph | Web tracker API | Optional |
| Spoiler Spheres | Spoiler log | Optional, later |
| Logic Explain | UT | "Why isn't this in logic?" Show the unmet requirements (a stretch goal; UT can do some of this now) |

**Multi-slot:** every slot gets its own tracker context (pack, logic engine and item state). The map and logic panels have a slot selector, or you can pop out one panel per slot.

**Logic source per slot** is chosen automatically, and you can override it:
1. **UT engine**, if the bridge is available and the world generates. This is the most accurate.
2. **Pack logic**, using the PopTracker pack's own Lua rules. It works without an Archipelago install.
3. **None**, which shows a plain checklist of missing locations.

---

## 3. How it's built

### Stack (decided: Tauri)
- **Rust core + Tauri 2 shell + web UI** (TypeScript with SvelteKit in SPA mode; dockview for the dockable panels). The map view, popups, dockable layout and styling are much easier in the web layer. The OBS overlays from Axolotl's web server can reuse the same components. Rust owns everything stateful: networking, packs, Lua, the bridge to the logic engine, and persistence.
- *Alternative:* pure Rust with **egui + egui_dock**, which is closest to Axolotl's ImGui feel and is a single native binary without a JS toolchain. Map rendering would use egui textures and painters. I'd pick this if you'd rather not touch TypeScript at all.

### Crate / module layout (Cargo workspace)
```
crates/
  ap-client/      multi-slot AP connection: archipelago_rs or tokio-tungstenite; reconnect, DataPackage cache (by checksum)
  session/        per-slot state: received items, checked/missing locations, hints, data storage, event bus
  pack/           PopTracker pack loader: zip/folder, manifest variants, items/maps/locations/layouts parsing, image cache
  pack-lua/       PopTracker Lua API on mlua (Lua 5.4, sandboxed): Tracker, ScriptHost, Archipelago handlers,
                  JsonItem/LuaItem, rule evaluator ($, @, ^, [], {}, :count), visibility rules
  logic/          LogicProvider trait + implementations: PackLogic, UtLogic, NoLogic
  ut-bridge/      launches and talks to the Python sidecar over JSON-RPC (stdio or localhost websocket)
  overlay-server/ optional axum HTTP/WebSocket server for OBS sources
  app/            Tauri commands and events, profiles, settings, layout persistence
bridge/
  brigantine_bridge/ small Python package / apworld that wraps UT's TrackerCore headlessly
ui/               TypeScript frontend (map canvas, docking, panels)
```

### The hard part: running UT logic from a Rust app
UT's logic needs Archipelago's Python, the user's installed apworlds, and UT itself. There are three ways to do it. **I recommend A, with B as a later fallback.**

- **A. Bridge apworld inside the user's Archipelago install (recommended).** We ship a small apworld, `brigantine_bridge.apworld`, that registers a headless launcher component. Brigantine launches it with `ArchipelagoLauncher.exe "Brigantine Bridge" -- --port N`. It imports UT's `TrackerCore`, accepts `connect / items / locations / hints / slot_data` messages and returns `{in_logic, sequence_break, events, regions, entrances}` over a localhost websocket. Because it runs in the same Archipelago version with the same apworlds and YAMLs the user already uses with UT, compatibility matches UT's. The bridge does **not** connect to the AP server itself; Brigantine forwards the state it already has, so there's one connection per slot.
- **B. Bundled Python runtime.** Ship embeddable CPython together with Archipelago source (MIT) and UT, and load the user's `.apworld` files from a folder. That's self-contained, but it's a large download and we'd have to track Archipelago version drift ourselves.
- **C. Embed Python in-process with PyO3.** That's fragile with a frozen Archipelago install, and one crash takes down the whole app. Not recommended.

Logic updates are debounced: they run off the UI thread, and a burst of items, such as a release, causes one re-evaluation.

### Name and ID mapping between AP and packs
- With pack logic, the pack's own Lua `AddItemHandler`/`AddLocationHandler` does the mapping, exactly as in PopTracker.
- With UT logic plus a pack map, we match pack section paths to AP location names. To do that we use the world's `tracker_world["poptracker_name_mapping"]` if present, then the pack's `ap_location` mapping tables if the pack's Lua exposes them (most AP packs have `scripts/autotracking/location_mapping.lua`). Last, we fall back to fuzzy name matching, and the user can fix mismatches by hand and save them per pack.

### Pack management
- A local pack library, so packs are shared across profiles, like Axolotl.
- Pack-to-game matching uses `manifest.json` `game_name`, plus a user override.
- Later: browse and update packs from PopTracker's pack-list JSON (the format the PopTracker pack manager uses).

### Persistence
`%APPDATA%\Brigantine\profiles\<name>\` holds config.toml, layout, saved connections (passwords in Windows Credential Manager via the `keyring` crate) and name-mapping overrides. Caches (DataPackages, packs, images) go in `%LOCALAPPDATA%\Brigantine\cache\`.

### Testing
- A protocol replay harness: record a real session's websocket traffic, then replay it into `session` and `logic`.
- A pack conformance suite: load a set of popular AP packs and compare pin colors against PopTracker for fixed item states.
- Bridge integration tests against a local `MultiServer.py` seed.

### Distribution
Tauri's MSI or NSIS installer, auto-update through the Tauri updater with GitHub Releases, and code signing later. `brigantine_bridge.apworld` is published with each release, and the app offers to install it into the detected Archipelago folder.

---

## 4. Milestones

| # | Milestone | Done when |
|---|---|---|
| 0 | Skeleton ✅ (2026-12-08) | Tauri + workspace builds; dockable empty panels; settings and profile persist |
| 1 | Text client ✅ (2026-12-08) | Connect 1..n slots; chat, feeds, hints, received items reach parity with Axolotl's core |
| 2 | Pack viewer ✅ (2026-12-08) | Load a PopTracker pack; render maps, pins and item grid; manual clicking works (no logic) |
| 3 | Pack logic ✅ (2026-12-08, 2 packs so far) | Lua runtime + rule evaluator; AP autotracking handlers; pin colors match PopTracker on 5+ real packs |
| 4 | UT bridge ✅ (2026-12-08) | Bridge apworld; in-logic list from UT for a slot; pins colored by UT; name mapping |
| 5 | Polish ✅ (2026-12-08) | Auto-tab maps, player-position icon, hint-from-map, logic-source switching, overlays |
| 6 | Extras (started: "why not in logic" ✅) | Pack browser/updater, spoiler spheres, "why not in logic", entrance tracking UI |

Milestones 1 and 2 can be built in parallel. Milestone 3 is the biggest piece of work, because PopTracker's Lua API surface is large and real packs use it in creative ways.

Known gaps after milestone 1:
- ~~No websocket compression~~: fixed after milestone 5 by moving the AP connection from tokio-tungstenite to `yawc` (MPL-2.0) with permessage-deflate; the server's "does not support compressed websocket connections" warning is gone.
- Passwords are not saved between runs (the OS keyring is planned).
- The overview panel is still a placeholder (milestone 5).

Notes from milestone 2:
- Packs are found in `%USERPROFILE%\PopTracker\packs`, `Documents\PopTracker\packs` and `%APPDATA%\Brigantine\packs`, as zips or folders. Variant folders override root files.
- Until the Lua runtime exists, the data files a pack loads are found by following literal `Tracker:Add*`, `ScriptHost:LoadScript` and `require` calls from `scripts/init.lua` (`crates/brigantine-pack/src/scan.rs`). Computed paths are reported as load warnings. Milestone 3 replaces this with real execution.
- Manual marks were saved per profile and pack; removed after milestone 5 (see below).
- Checked against Clair Obscur 0.5.0 and TTYD 1.1.4. Their remaining load warnings are typos inside the packs (refs to misspelled locations, five missing map images in Clair Obscur).

Notes from milestone 3:
- Packs now load by running `scripts/init.lua` in an embedded Lua 5.4 (`mlua`, vendored), against Brigantine's own implementation of PopTracker's API (`crates/brigantine-pack/src/runtime.rs`): Tracker, ScriptHost (watches, Lua items, async scripts run synchronously), Archipelago handlers, AutoTracker stubs, ImageReference, AccessibilityLevel/Highlight. The static scan stays as the fallback when init loads nothing.
- Sandbox: no `io`, no `os.execute`/`remove`/`rename`/`exit`/`getenv`, no `dofile`/`loadfile`/`package.loadlib`; `require` loads only from the pack. Script output goes to a log (`pack_log` command).
- One `pack-host` thread owns the runtime; commands and Archipelago events are sent to it as jobs, and it emits `pack-state` after each change and `pack-hint` for `Tracker:UiHint`.
- Autotracking binds to the first connected slot whose game matches the pack's `game_name`, or to the slot picked under Pack → Track slot. Brigantine connects as a tracker: pack calls to `LocationChecks`, `LocationScouts` and `StatusUpdate` are logged and ignored; `Get` and `SetNotify` are forwarded.
- Pin colors: green in logic, orange sequence break, blue inspectable, yellow partly reachable, red out of logic, gray done. Hidden pins and sections (visibility rules) are not drawn.
- Verified on Clair Obscur 0.5.0 with a seed from the local Archipelago install on a local server: auto-binding, slot_data options, received items and checked locations all reach the pack. All 14 sphere-1 locations from the spoiler that map to pack sections show as in logic. TTYD 1.1.4 runs its Lua items (139). Load takes about 20 ms (release) and a full logic pass about 1 ms.
- Still open from the milestone's "done when": side-by-side color comparison with PopTracker itself, on 5+ packs (Outer Wilds and Sekiro packs still to find). Emulator memory autotracking is not supported (its hooks are accepted and ignored).

Notes from milestone 4:
- The bridge is `bridge/brigantine_bridge` (Python, MIT). `src-tauri/build.rs` zips it into `brigantine_bridge.apworld` with fixed timestamps and the app embeds it. The In Logic panel offers to install it (or update it when the installed bytes differ) into `<Archipelago>\custom_worlds`. It adds a hidden launcher component and a hidden placeholder world, so generation is unaffected.
- The Archipelago folder is found at `C:\ProgramData\Archipelago`, `%LOCALAPPDATA%`, `Program Files` or the user folder, or set under Panels → Archipelago folder. UT must be installed there (`custom_worlds\tracker.apworld`).
- Brigantine opens a localhost TCP listener on a random port and starts `ArchipelagoLauncher.exe "Brigantine Bridge" -- --port N --token T` without a console window. The bridge connects back and says hello with the token and the AP and UT versions; then it's JSON lines, one UT `TrackerCore` per slot. The bridge never talks to the AP server: the `ut` worker in `src-tauri/src/ut.rs` forwards each slot's game, slot_data, received items, missing locations and hints, batching bursts of changes into one update.
- Worlds that need a YAML (no `ut_can_gen_without_yaml`) are built from Archipelago's `Players` folder, as UT does; when that fails, the panel says so.
- Pin colors come from UT when the pack defines a `LOCATION_MAPPING` table (AP location id → `@section` codes, the usual AP pack convention) and UT has results; mapped sections take UT's level, unmapped ones keep the pack's. Pack → Logic switches between Automatic, Pack rules and Universal Tracker.
- Verified on the Clair Obscur seed: install from the panel, bridge start (about 4 s), track (under 0.3 s), 29 locations in logic grouped by region. UT and the pack's rules agree on pins (66 vs 68 in-logic sections; the pack also marks 2 sequence breaks). Checking 5 in-logic locations from another client took the list from 29 to 26 live.
- Not done: `tracker_world["poptracker_name_mapping"]`, fuzzy name matching and hand-fixed mappings (only `LOCATION_MAPPING` is read); per-entrance and event display beyond counts.

Notes from milestone 5:
- Hint from the map: a pin's popup lists a Hint button for each unchecked AP location behind its sections (through `LOCATION_MAPPING`), which sends `!hint_location <name>` as the tracked slot. The button shows the cost (`hint_cost`% of the slot's locations, at least 1), is disabled when the slot can't afford it, and goes away once the section is hinted.
- Auto-tab: packs switch tabs with `Tracker:UiHint("ActivateTab")` from their data-storage handlers (Clair Obscur watches `<slot>-coe33-currentLocation`). Pack → "Follow the game" turns it off. Verified by writing the key from a second client.
- Pin overlays, drawn in screen space so they stay readable when zoomed out: ★ on pins with an unchecked hinted section, and (Pack → "Check counts on pins") the number of checks left when more than one.
- Overview panel: every player with game and client status (Brigantine subscribes to `_read_client_status_<team>_<slot>`; those keys are not passed to pack handlers), your own slots' progress, and, when you paste the room's address, everyone's checks and last activity from the web host's tracker API (`/api/room_status`, `/api/tracker`, `/api/static_tracker`; any web host, refreshed every minute, address remembered per seed).
- Panels opened from the menu go next to a related panel (Overview beside Chat, and so on) instead of on top of the active one.
- Player-position icon: done later (see below).

Notes from milestone 6 (so far):
- "Why isn't this in logic?": the bridge keeps each slot's last UT state and answers `explain` for a location: in logic / sequence break / not; the world's own rule explanation when it has one (`explain_rule`, or `explain_json` from Archipelago's `rule_builder`, used by Outer Wilds); whether the location's region is reachable, its entrances, and the blocking frontier (entrances out of reachable regions whose rule fails); and which single progression items would each put it in logic (every progression item of the world is tried on a copy of the state, with a 20 s budget; 278 items take about 15 ms for Clair Obscur).
- The In Logic panel can also list out-of-logic locations; clicking any location there, or "Why?" in a map pin's popup, shows the explanation.
- Worlds with plain lambda rules (Clair Obscur, Sekiro) get the region, frontier and unlock analysis but no rule text. It needs a world to publish the player's position (UT's `tracker_world` map keys), and none of the installed worlds do; nothing in PopTracker packs provides it either.

---

## 5. Dev machine notes (checked 2026-12-08)
- Archipelago is installed at `C:\ProgramData\Archipelago`, with UT (`tracker.apworld`) in `custom_worlds`. That makes option A practical right away.
- Custom worlds installed: Clair Obscur, Don't Starve Together, Forbidden Memories, Monster Hunter World, Outer Wilds, Pokémon XD, Sekiro, Super Mario Sunshine, TTYD, XCOM 2 WotC. These are candidate test targets.
- Node 24 / npm 11, VS 2022 Build Tools (MSVC 14.44) and WebView2 are present. Rust was installed with `rustup` on 2026-12-08.

## 6. Open questions for you
1. ~~**UI tech**~~: **Decided (2026-12-08): Tauri 2 with a web frontend.**
2. ~~**UT logic**~~: **Decided: option A.** Use the user's Archipelago install with a bridge apworld.
3. ~~**License**~~: **Decided: our own project, MIT.** PopTracker support will be written from its format docs, with no PopTracker code copied.
4. ~~**First targets**~~: **Decided: Outer Wilds, Clair Obscur and Sekiro.** UT hooks found in the installed apworlds:
   - Outer Wilds: `ut_can_gen_without_yaml` + `generation_is_fake`. UT can generate from slot_data alone, with no YAML needed. This is the best first target.
   - Sekiro: `interpret_slot_data`. It needs a YAML (`Cassian_Sekiro.yaml` is in Players); slot_data then corrects the generation.
   - Clair Obscur: no UT hooks. It relies on the YAML in Players (`clair-obscur.yaml`) matching the real seed, so randomized options can make it drift out of sync.
   - None of the three set `tracker_world`. Maps must come from external PopTracker packs, matched to locations by Brigantine's name-mapping layer. Still to do: find PopTracker packs for Outer Wilds and Sekiro.
   - **Clair Obscur pack (found):** `%USERPROFILE%\PopTracker\packs\ClairObscurAP_Poptracker.zip`, v0.5.0 by Demorck, Yezzdia & Melodysammy (GitHub `Demorck/ClairObscur-Archipelago-Poptracker`). It has 253 files: 131 PNGs, 99 JSON and 11 Lua. Its structure:
     - `locations/*.json` holds the pins on maps as `ref` sections pointing at `locations/logics/*.json`, which hold the actual sections and `access_rules`. The pack makes heavy use of `ref`, `[optional]` rules, `$func|arg` calls and `visibility_rules` (e.g. `$shop_count|N`).
     - `scripts/autotracking/location_mapping.lua` maps **AP location ID → one or more section paths** (`[333306] = {"@Entrance - .../...", ...}`), and `item_mapping.lua` maps AP item ID → `{code, type, increment}`. **This gives the UT-logic + pack-map mode an exact ID→pin mapping, with no fuzzy name matching.** Plan: run the pack's mapping scripts in the Lua sandbox and read the `LOCATION_MAPPING` / `ITEM_MAPPING` globals. This is the convention most AP packs follow; fuzzy matching stays as a fallback.
     - Its `archipelago.lua` reads slot_data options (shop counts, gestral shuffle) into pack settings items, so pack logic depends on the Clear and slot_data handlers being implemented faithfully.
     - `autotab_mapping.lua` switches map tabs from a data-storage key.
   - A **TTYD pack** (`TTYD-poptracker.zip`) is also installed, and PopTracker 0.36.0 is at `Desktop\poptracker` for side-by-side comparison of pin colors.
5. **Platforms:** Windows only, or keep Linux/macOS possible? Tauri and egui both allow it cheaply.
6. **Repo:** should I create it on your GitHub? I'd need `gh` installed and authenticated, or you create the empty repo.

## Changes from walkthrough feedback (2026-12-08)

- Manual marking removed. Brigantine always has an AP connection, so pack items, sections and pins are display-only and change only from the connected slot. Pack clicks, "Mark all checked", "Clear manual marks" and the saved per-pack marks file are gone. The pack's own clickable settings items (such as Clair Obscur's auto-tab toggle) stay at their defaults; Brigantine's "Follow the game" toggle covers auto-tab.
- Pin colors fixed to match PopTracker: partial and sequence break were swapped. Pins can split into triangles (on by default), and hints glow in their status color instead of a ★ badge on the map.
- Map popups list checks by name only; clicking one opens its explanation and a Hint button. The explanation follows whatever colors the pins: Universal Tracker's, or the pack's own rules. For pack rules, Brigantine evaluates each rule term and marks it passed, missing, or missing-but-optional (a sequence break). For script terms it records which items the script counts through `ProviderCountForCode`, then reruns the script with more of each item (one at a time, doubling then bisecting) to find how many it wants, e.g. "Picto: 40 of 41". Scripts that read items another way (`FindObjectForCode`) show only pass or fail.
- Fixed: the server sends the received items in the same frame as `Connected`, and the handshake dropped everything after `Connected`, so a fresh connection could start with no items until the next one arrived.
- The In Logic panel follows the same source as the map. Under the pack's rules it lists the tracked slot's unchecked locations through `LOCATION_MAPPING`, each rated by its best section (in logic, sequence break, or out of logic), and a click shows the pack-rule explanation. Under UT it is unchanged. On the Clair Obscur seed the two agree check for check (142 locations behind 143 open green sections); the map's other 63 green sections have no Archipelago location in this seed (e.g. merchant items 5 to 8).
- In Logic rows carry a dot in the map's colors (purple for excluded checks); expanding one shows the excluded note and, for a hinted check, the hinted item, who it is for and its status. UT explanations no longer say when no single item unlocks a check.
- Fixed: panels could not be dragged in the app window on Windows. Tauri's file drag-drop handler (on by default) takes the window's OLE drop target, so the page never sees dragover or drop; `dragDropEnabled` is now off. App icon: a tilted anchor (`src-tauri/icons/source.svg`).
- The Overview panel is now the Tracker (same panel id, so saved layouts keep it): an "All checks" bar for the whole multiworld, then a bar per player. Other players' checks come from read-only tracker logins to their slots (`brigantine-ap::observe`: tags `Tracker`, no items, no slot data; counts from `Connected`, then `RoomUpdate`), always on whenever a slot is connected (the "Live" toggle was removed); the web tracker address still works as a fallback. The server announces each login once, and a login sets a never-connected player's status to Connected. Verified on a local three-player ChecksFinder seed: 5/25 and 3/25 for the other two players, updated live.
- The web tracker address moved from the Tracker panel to a "Web tracker" menu in the top bar (shown once a room is known), backed by a shared store (`src/lib/overview/store.svelte.ts`) that reads it every minute and remembers it per seed, so other panels (Hints, say) can use the same data.
- The Hints panel shows every player's hints when the web tracker is set (an "All players" toggle, on by default). `web_tracker` now also returns the hints from `/api/tracker`, read from the host's tuples, listed once each, and named with the connected room's data package (`Session::foreign_hint_views`); they can't be updated from here. Verified with a stand-in web host on the local ChecksFinder seed.
- Player-position icon: for worlds whose `tracker_world` has `location_setting_key` and `location_icon_coords` (UT's format), the bridge (`position_key`, `position`; bridge version 3) gives the key with `{player}`/`{team}` filled in and runs the world's function. The UT worker watches the key on the slot's connection (SetNotify + Get, again after a reconnect) and bumps `positions[slot]` in `ut-state` on each change; each map view asks `ut_position(slot, map index)` for its own map, like UT, and draws a generic marker there (a blue dot with a pulsing halo, the same for every game; the icon the world names is ignored); negative coordinates or None hide it. It needs the bridge running but not a generated slot. First verified with a temporary stand-in `tracker_world` on Clair Obscur, then (2026-12-09) with the Clair Obscur world's own position reporting, live from the mod.
- Fix (2026-12-09): removing a slot now releases the map's pack binding (`PackManager::slot_removed`, called from `ap_remove` after the session drops the slot) and rebinds to the next fitting connected slot. Before, re-adding the same player got a new slot id the pack refused (it was still bound to the dead id), so the map and position icon froze while In Logic (UT) kept updating.
- Auto-connect (2026-12-09): at startup the profile's saved slots with `auto_connect = true` are connected to the profile's server, without a password (`ap::auto_connect`, from setup; shares `add_slot` with `ap_connect`). Once per process, so page reloads don't double it; profile switches don't trigger it. A refused login is fatal (no retry loop), so a password room shows the error on the chip.
- DeathLink in the feeds (2026-12-10): slot connections add the `DeathLink` tag (receive only; Brigantine never sends one), the observer logins don't (`observer_tags`). A `Bounced` tagged DeathLink becomes a `death_link` log entry ("☠ <source> died: <cause>"), deduped across connections by time and source, personal when the source is one of the user's slots; shown in the Full and Personal Feeds, in soft red. The pack still gets the bounce.
- Logic comparison (2026-12-10): the In Logic panel fetches the pack's own levels (`pack_location_levels`, never UT-overridden) alongside Universal Tracker's result for the tracked slot, whichever drives the map, and shows "N differ" in its summary only when they disagree. The toggle lists only disagreeing locations (UT-only ones as "no section"), each annotated with both verdicts; expanding one shows both explanations. Partial counts as a sequence break, Inspect as out, as elsewhere. Both sides update at slightly different moments, so a difference can flash briefly after an item arrives.
- Pack sequence breaks under UT logic (2026-12-10): `ut_levels` keeps a section the pack rates Sequence Break when UT has its location out of logic (UT in logic still wins). UT reports breaks only for worlds with glitch logic, so worlds without it (Clair Obscur) lost every pack break under Auto. The In Logic panel does the same for the tracked slot. Such locations still count as differences.
- `--profile` is a one-off (2026-12-10): `open_startup` records the last-used profile only for a plain launch, so a `--profile` launch no longer changes which profile the next plain launch opens. Switching profiles in the app still records it.
- Reload worlds (2026-12-10): the In Logic summary has a "↻ Reload worlds" button while UT is ready; it restarts the bridge (`ut.restart()`, Job::Start), whose new Python process reads custom_worlds again, then re-sends every connected slot. Re-picking the pack does not reload worlds.
- Logic bar (2026-12-10): under the In Logic counts, a thin bar of all the slot's checks: checked (gray), in logic, sequence breaks, out of logic (map colors), and in pack mode any unchecked locations the pack maps no section to (dark). Hover a segment for its count and share.
- In Logic summary label (2026-12-10): the "Universal Tracker / pack rules" source label is gone; "Using pack rules" shows only when Auto fell back to the pack's rules because UT has no result for the tracked slot.
- Reload worlds moved (2026-12-10): out of the In Logic summary into the Panels menu ("Reload Archipelago worlds", under the Archipelago folder), enabled while UT is ready.
- Softer logic palette (2026-12-10): one set of logic colors in theme.css (`--pin-normal/none/sequence/partial/inspect/cleared` plus `--pin-mix-*` for PopTracker's mixed-pin states), "clear and bright" (saturated, not neon) by default, with a colorblind-friendly set (Okabe–Ito based: teal in logic, orange out) behind Panels ▸ Colorblind-friendly colors (localStorage, `data-palette` on the root, `palette.svelte.ts`); map pins, popup dots, the In Logic list, bar and counts, and explanations all use them (sequence breaks were orange in the counts, yellow elsewhere; now one amber). The In Logic bar is square and edge to edge, standing in for the line under the summary (on trial).
- "Night watch" look, prototype (2026-12-10): darker base (`--bg #0b0f14`, panels `#10161d`, borders `#1f2a36`), teal `--accent` as the one accent (`--accent-hover`, `--accent-text`); `button.primary` for the main action (Connect / Add slot); `.num` + `--font-num` (Cascadia Mono / Consolas, tabular) for changing numbers (slot progress, feed times, In Logic counts, Overview); uppercase spaced wordmark in teal; a teal line on the shown dockview tab, full strength in the focused group. Not yet: spacing/radius/type-size tokens, shared components, one icon set.
- UI foundations (2026-12-10): tokens in theme.css for spacing (`--space-0`…`--space-6`), corners (`--radius-sm`, `--radius`, `--radius-pill`) and type sizes (`--text-xs/sm/md`); every component's padding, gaps, margins, radii and font sizes moved onto them (raw values remain only for pixel details such as icon grids and badges). `ui.css` holds the shared pieces (`.toolbar`, `.empty`, `.toggle`, `.field`, `.menu`/`.menu-root` with menu items, `.dim`); the panels, top bar and slot menu dropped their own copies. `ui/Toggle.svelte` is the one checkbox-with-label, used in the menus. Icons: Lucide (`@lucide/svelte`, imported per icon from `@lucide/svelte/icons/<name>`) for the wordmark anchor, menu chevrons, close and forget buttons, hint marks (message-circle-question-mark, in place of a star), region carets and sort arrows; `svg.lucide` aligns them in ui.css. Text symbols (menu paths with ▸, → in explanations, ×N counts, ✓ in pack explanations, ☠ in DeathLink lines) stay as text.
- Ref sections follow their target's visibility (2026-12-10): a `ref` section is hidden when the section it mirrors is, so checks the pack hides for a seed (e.g. Clair Obscur's merchant items beyond the seed's count) no longer show on the region maps' ref pins. Pin check counts skip hidden sections too, as pin colors and popups already did (Blabary showed 8 for 3 checks). Test: `refs_hide_with_their_target`.
- In Logic state icons (2026-12-10): rows and the counts show circle-check (in logic), circle-exclamation-point (sequence break), circle-slash (out of logic) in the state colors, so the state does not rest on color alone. Excluded (package-x, `--excluded`) and hinted are marks beside the state icon, since either combines with any state. Region headers show a tally per state with its icon. Expanded rows box the hint and excluded notes like the explanation; explanation boxes are edged in their verdict's color, and a hint's priority shows at its head's right only when the server gave one. Hints use one hue (`--hint`, pink) everywhere; the priority is said in words. Hinted map pins carry a pink dot (40% of the pin as drawn, 3px floor, a black ring as thick as the pins' border at the same zoom) in place of PopTracker's glow, on the upper-right of the shape itself: the box corner for squares, the top-right vertex of trapezoids (entrances), the upper-right edge of diamonds and the right edge of triangles (`CORNER` in MapView). Count badges scale the same way (text at 55% of the pin as drawn, 6px floor) and anchor to the same shape point (`CORNER`), just right of the hint dot when a pin has both. Map popups share the list's pieces: `ui/StateIcon.svelte` for each section's state (plus an eye for look-only and a gray check once done) and `ap/HintNote.svelte` when a hinted check is expanded. Popup rows run state, hint mark, name, like the list; details indent to the name. Asking for a hint is a full-width button after the explanation and goes through `ui/ConfirmDialog.svelte` (a modal `<dialog>`: the command, the slot, and the point cost; Escape closes only it) before anything is sent. The button is `ap/AskHint.svelte`, shared with the In Logic list's expanded rows, and the Panels menu's "Hint request buttons" option (`prefs.svelte.ts`, localStorage) hides it in both. Options dialog (2026-12-10): a gear button at the end of the top bar opens `OptionsDialog.svelte`, every option with a line on what it does, in three sections: Display (colorblind colors, split pin colors, pin counts), Tracking (follow the game, hint request buttons) and Archipelago (streamer mode, Archipelago folder, Reload Archipelago worlds). The Pack and Panels menus keep only actions and per-pack choices (track slot, logic source). Numbers (2026-12-10): `.num` is the body font (Segoe UI) with tabular figures, in place of Cascadia Mono, which sat off the text's baseline. The In Logic bar stays edge to edge with checked checks last, labeled "N checked" at the summary's right; whole counts wrap in a narrow panel. The Tracker panel matches: square 5px bars in the accent on a quiet track (no red-to-green hue), the overall bar edge to edge under its head. Dropdowns are `ui/Select.svelte`, drawn by the app so the open list matches it (a native `<select>` list is drawn by Windows): the inputs' look closed, the menus' look open, a check on the current choice, the list on `<body>` (clear of clipping panels) flipping up near the bottom; arrows, Home/End, Enter/Space, Escape (closes only the list) and Tab. All six native selects are gone (In Logic, Pack menu ×2, Chat, Received, Hints status). In Logic's toolbar: slot picker (slot name only, game on hover), Sequence breaks, Out of logic, then the filter on its own line. Rows highlight across the whole panel width on hover and while expanded. Hint marks take their color from the hint priority (`--hint-*` in theme.css), shared with the map's pin glows and popups. Expanded details indent to the name.
- Top bar: slot chips never shrink below their text; connection errors hang below the connect form instead of taking room in the bar; the menus keep one line and the pack name truncates first.

- **Why (Universal Tracker), as missing requirements.** Worlds whose rules are plain code (Clair Obscur) can't describe themselves, so the old box fell back to region paths ("Blocked at", "Ways in"). The bridge now works it out: the region's reachability in logic and with sequence breaks; for a region not in logic, one small set of items that would put it there (start from everything the seed still holds, drop or lower each item while it still works, biggest stacks first, within the explain budget); the items and regions the location's rule names, read from its code constants, closures, defaults and globals, with have counts and, for items fixed at a location, where they come from; and for a failing rule that names nothing missing, what passes it. The box shows one flat "Missing requirements" list, one row per item with the count still needed: the slash icon when the check can't be reached without it, the "!" when it's only needed to be in logic. Items you have get no row. Hard rows come first (an "any one of" group sits with its kind). Rows in logic get no Why box, in the In Logic panel or the map popup; the pack-vs-UT comparison still shows both. Both Why boxes use the app's state icons for their marks. In Logic can have several rows open at once.

- **Tracker panel:** each row is its own bar, separated by a small gap: a wash of the row's color fills it from the left to the player's progress, ending in a bright edge, with the count and then the percent on the right. The color follows progress through the map's pin colors (red, orange, yellow, green), blended with `color-mix` from the theme's variables; blue once the player reached their goal. Rows without a count keep the same height, with the reason where the count would be. No client statuses are shown.
- **Drop a pack to add it:** dropping a PopTracker pack's .zip anywhere on the window saves it to Brigantine's own pack folder (`%APPDATA%\Brigantine\packs`) through `pack_import`, after checking it is a pack; a file of the same name is replaced. Uses the page's drop events and sends the bytes, since Tauri's file drop stays off for panel docking. Folders, .apworld files and other files get a note saying why they weren't added.
- **Reconnecting:** the address field stays editable with slots in the bar; a new address turns the button into "Change address", which moves every slot to it (`ap_set_server`) for a room that woke on another port. A slot's menu offers "Reconnect now" whenever it isn't connected, and Disconnect while it is connecting. A slot that got in before keeps retrying after a fresh start (Reconnect now, a new address) instead of stopping at the first failure.
- **In Logic summary:** counts count to their new value with a short glow (`ui/Count.svelte`), and the bar's segments slide; switching slots jumps. The "N differ" button waits until a difference has lasted 1.5 s, since a new check reaches the pack and Universal Tracker a moment apart and the brief disagreement flashed the button in and out. **Go mode:** the bridge evaluates the world's completion condition on UT's state (and on its sequence-break state) and reports `goal`; the summary leads with a green "Go mode" pill, or a yellow one when only sequence breaks reach the goal.


- **Your slots vs tracked slots:** each slot chip's menu has "This is me". Your slots' names show in the app's teal (not Archipelago's magenta, which clashed with the hint pink), and only their items, hints and deaths go in the Personal Feed. Other connected slots are tracked in full. A new slot is yours only if you have none yet; profiles from before this treat every saved slot as yours. Changing it re-marks past messages.

- **Tables:** Hints and Received Items columns can be resized by dragging the edge of a header (double-click resets one). Hints has a filter button (the same popup as In Logic's, ui/OptionsMenu.svelte) with Hide found, All players, and which columns show and in what order. Sorting Hints by Item sorts by importance: progression, useful, filler, then traps, then by name. Column layouts are saved per table in the browser storage.

- **In Logic, checked locations:** the filter popup's "Checked" option also lists locations already checked, gray and struck through as on the map, after the open ones in each region. Their regions come from Universal Tracker (the bridge now gets the server's checked list and returns it with regions), so the option needs UT running.

- **No Profile menu; rooms and packs remembered instead.** The Profile menu is gone from the top bar (profiles still exist underneath, and `--profile` still picks one). Settings keep up to five earlier rooms with their slots: the address box offers them, and typing one brings its slots back as dashed chips. Opening a pack remembers it for the pack's game; when one of your slots connects and the open pack is for none of the connected games, the pack last used for that slot's game reopens. Slot chips no longer show a check count.
