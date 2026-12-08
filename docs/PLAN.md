# Brigantine: Plan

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
- **Licence:** GPL-3. If we want our app under another licence, we must write our own implementation from the published *format docs* and not copy PopTracker's source. Packs are data and are not affected.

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

**Pin colours** match PopTracker's defaults and rules (TrackerView::CalculateLocationState): each open section adds green (in logic), red (not in logic), yellow (sequence break or other partial level) or blue (inspectable) to the pin. By default a mixed pin is split into four coloured triangles, as in PopTracker; with "Split pin colours" off it takes PopTracker's blended colour (orange for some in logic, some not). Grey means done. A badge can show remaining checks. A hinted location glows behind its pin in the hint status colour (gold priority, white unspecified, slate blue no priority, red avoid), taking the highest status of its open sections.

**Panels:**
| Panel | Source | Notes |
|---|---|---|
| Map | Pack `maps.json`/`locations.json` | Pan, zoom and fit; auto-switch tab via a pack's or UT's data-storage key; player-position icon |
| Item grid | Pack `layouts.json` + `items.json` | Read-only: filled from the AP connection |
| Logic list | UT or pack logic | Grouped by region, filterable; categories are in logic, sequence break, hinted, excluded, out of logic |
| Chat / Full Feed / Personal Feed | AP `PrintJSON` | Like Axolotl: identity selector, colouring, filters, copy |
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
- A pack conformance suite: load a set of popular AP packs and compare pin colours against PopTracker for fixed item states.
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
| 3 | Pack logic ✅ (2026-12-08, 2 packs so far) | Lua runtime + rule evaluator; AP autotracking handlers; pin colours match PopTracker on 5+ real packs |
| 4 | UT bridge ✅ (2026-12-08) | Bridge apworld; in-logic list from UT for a slot; pins coloured by UT; name mapping |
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
- Pin colours: green in logic, orange sequence break, blue inspectable, yellow partly reachable, red out of logic, grey done. Hidden pins and sections (visibility rules) are not drawn.
- Verified on Clair Obscur 0.5.0 with a seed from the local Archipelago install on a local server: auto-binding, slot_data options, received items and checked locations all reach the pack. All 14 sphere-1 locations from the spoiler that map to pack sections show as in logic. TTYD 1.1.4 runs its Lua items (139). Load takes about 20 ms (release) and a full logic pass about 1 ms.
- Still open from the milestone's "done when": side-by-side colour comparison with PopTracker itself, on 5+ packs (Outer Wilds and Sekiro packs still to find). Emulator memory autotracking is not supported (its hooks are accepted and ignored).

Notes from milestone 4:
- The bridge is `bridge/brigantine_bridge` (Python, MIT). `src-tauri/build.rs` zips it into `brigantine_bridge.apworld` with fixed timestamps and the app embeds it. The In Logic panel offers to install it (or update it when the installed bytes differ) into `<Archipelago>\custom_worlds`. It adds a hidden launcher component and a hidden placeholder world, so generation is unaffected.
- The Archipelago folder is found at `C:\ProgramData\Archipelago`, `%LOCALAPPDATA%`, `Program Files` or the user folder, or set under Panels → Archipelago folder. UT must be installed there (`custom_worlds\tracker.apworld`).
- Brigantine opens a localhost TCP listener on a random port and starts `ArchipelagoLauncher.exe "Brigantine Bridge" -- --port N --token T` without a console window. The bridge connects back and says hello with the token and the AP and UT versions; then it's JSON lines, one UT `TrackerCore` per slot. The bridge never talks to the AP server: the `ut` worker in `src-tauri/src/ut.rs` forwards each slot's game, slot_data, received items, missing locations and hints, batching bursts of changes into one update.
- Worlds that need a YAML (no `ut_can_gen_without_yaml`) are built from Archipelago's `Players` folder, as UT does; when that fails, the panel says so.
- Pin colours come from UT when the pack defines a `LOCATION_MAPPING` table (AP location id → `@section` codes, the usual AP pack convention) and UT has results; mapped sections take UT's level, unmapped ones keep the pack's. Pack → Logic switches between Automatic, Pack rules and Universal Tracker.
- Verified on the Clair Obscur seed: install from the panel, bridge start (about 4 s), track (under 0.3 s), 29 locations in logic grouped by region. UT and the pack's rules agree on pins (66 vs 68 in-logic sections; the pack also marks 2 sequence breaks). Checking 5 in-logic locations from another client took the list from 29 to 26 live.
- Not done: `tracker_world["poptracker_name_mapping"]`, fuzzy name matching and hand-fixed mappings (only `LOCATION_MAPPING` is read); per-entrance and event display beyond counts.

Notes from milestone 5:
- Hint from the map: a pin's popup lists a Hint button for each unchecked AP location behind its sections (through `LOCATION_MAPPING`), which sends `!hint_location <name>` as the tracked slot. The button shows the cost (`hint_cost`% of the slot's locations, at least 1), is disabled when the slot can't afford it, and goes away once the section is hinted.
- Auto-tab: packs switch tabs with `Tracker:UiHint("ActivateTab")` from their data-storage handlers (Clair Obscur watches `<slot>-coe33-currentLocation`). Pack → "Follow the game" turns it off. Verified by writing the key from a second client.
- Pin overlays, drawn in screen space so they stay readable when zoomed out: ★ on pins with an unchecked hinted section, and (Pack → "Check counts on pins") the number of checks left when more than one.
- Overview panel: every player with game and client status (Brigantine subscribes to `_read_client_status_<team>_<slot>`; those keys are not passed to pack handlers), your own slots' progress, and, when you paste the room's address, everyone's checks and last activity from the web host's tracker API (`/api/room_status`, `/api/tracker`, `/api/static_tracker`; any web host, refreshed every minute, address remembered per seed).
- Panels opened from the menu go next to a related panel (Overview beside Chat, and so on) instead of on top of the active one.
- Not done: the player-position icon.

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
3. ~~**Licence**~~: **Decided: our own project, MIT.** PopTracker support will be written from its format docs, with no PopTracker code copied.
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
   - A **TTYD pack** (`TTYD-poptracker.zip`) is also installed, and PopTracker 0.36.0 is at `Desktop\poptracker` for side-by-side comparison of pin colours.
5. **Platforms:** Windows only, or keep Linux/macOS possible? Tauri and egui both allow it cheaply.
6. **Repo:** should I create it on your GitHub? I'd need `gh` installed and authenticated, or you create the empty repo.

## Changes from walkthrough feedback (2026-12-08)

- Manual marking removed. Brigantine always has an AP connection, so pack items, sections and pins are display-only and change only from the connected slot. Pack clicks, "Mark all checked", "Clear manual marks" and the saved per-pack marks file are gone. The pack's own clickable settings items (such as Clair Obscur's auto-tab toggle) stay at their defaults; Brigantine's "Follow the game" toggle covers auto-tab.
- Pin colours fixed to match PopTracker: partial and sequence break were swapped. Pins can split into triangles (on by default), and hints glow in their status colour instead of a ★ badge on the map.
- Map popups list checks by name only; clicking one opens its explanation and a Hint button. The explanation follows whatever colours the pins: Universal Tracker's, or the pack's own rules. For pack rules, Brigantine evaluates each rule term and marks it passed, missing, or missing-but-optional (a sequence break). For script terms it records which items the script counts through `ProviderCountForCode`, then reruns the script with more of each item (one at a time, doubling then bisecting) to find how many it wants, e.g. "Picto: 40 of 41". Scripts that read items another way (`FindObjectForCode`) show only pass or fail.
- Fixed: the server sends the received items in the same frame as `Connected`, and the handshake dropped everything after `Connected`, so a fresh connection could start with no items until the next one arrived.
