# Brigantine

A Windows desktop app for [Archipelago](https://archipelago.gg) multiworlds that combines three tools in one window:

- a multiworld text client (chat, item feeds, hints, received items, several slots at once),
- map tracking with existing [PopTracker](https://github.com/black-sliver/PopTracker) packs,
- logic checking powered by [Universal Tracker](https://github.com/FarisTheAncient/Archipelago), running against your own Archipelago install.

See [docs/PLAN.md](docs/PLAN.md) for the design and milestones.

**Status:** milestone 5, polish. Brigantine connects one or more slots of a multiworld and shows chat, the full and personal item feeds, hints (with status changes) and received items. It runs PopTracker packs (from PopTracker's pack folder) with their Lua scripts: maps, pins colored by the pack's logic, and the item grid, kept up to date from the connected Archipelago slot (packs are display-only; there is no marking by hand). With Universal Tracker installed in the local Archipelago, the In Logic panel lists what each slot can reach now, and pins can be colored by UT instead of the pack. You can ask for a hint from a map pin, the map follows the game when the pack supports it, and the Overview panel shows every player's status and progress (everyone's checks need the room's web address).

## Layout

```
crates/brigantine-core/  UI-independent Rust: profiles, settings (later: session, packs, logic)
src-tauri/               Tauri shell: window, commands exposed to the frontend
src/                     SvelteKit + TypeScript frontend
  lib/backend.ts         typed command wrappers (+ a localStorage stand-in for browser-only dev)
  lib/Dock.svelte        dockview host; saves layout to the active profile
  lib/panels.ts          panel registry and default layout
bridge/                  the Brigantine Bridge apworld (runs Universal Tracker inside Archipelago)
docs/PLAN.md             design document
```

## Development

Requirements: Rust (stable, MSVC toolchain), Node 20+, the Visual Studio C++ build tools, and WebView2 (included with Windows 10/11).

```powershell
npm install
npm run tauri dev          # full app with hot reload
npm run dev                # frontend only, in a browser (uses the localStorage stand-in)
cargo test --workspace     # Rust tests
npm run check              # Svelte/TypeScript type check
```

Start with a specific profile: `brigantine --profile=summer-async`. Profiles are stored in `%APPDATA%\Brigantine\profiles\`.

> **Long paths:** if the checkout is in a deeply nested folder, MSVC's linker can fail with `LNK1104` because build paths exceed 260 characters. Set `CARGO_TARGET_DIR` to a short path (for example `C:\cargo-target\brigantine`) or move the checkout closer to the drive root.

### Releasing

The app looks for new versions in this repository's GitHub releases, and only accepts installers signed with the update key.

1. Raise the version in `src-tauri/tauri.conf.json`, `Cargo.toml` and `package.json`; commit and push.
2. Build the installer: `powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1`
3. Publish it: `powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1 -Notes "What changed"`

The top of `scripts/publish-release.ps1` says how to make the key, which is done once.

## License

MIT. Brigantine reads PopTracker packs according to PopTracker's published format documentation, and it does not include any PopTracker source code (PopTracker itself is GPL-3).
