# Working on Brigantine

## Layout

```
crates/brigantine-core/  UI-independent Rust: profiles, settings
crates/brigantine-ap/    the Archipelago connection: slots, chat, items, hints
crates/brigantine-pack/  PopTracker packs: scripts, maps, items and rules
crates/brigantine-ut/    Universal Tracker, through the bridge
crates/brigantine-relay/ the relay server
src-tauri/               Tauri shell: window, commands exposed to the frontend
src/                     SvelteKit + TypeScript frontend
  lib/backend.ts         typed command wrappers (+ a localStorage stand-in for browser-only dev)
  lib/Dock.svelte        dockview host; saves layout to the active profile
  lib/panels.ts          panel registry and default layout
bridge/                  the Brigantine Bridge apworld (runs Universal Tracker inside Archipelago)
docs/                    design notes (PLAN.md, RELAY.md) and relay hosting (HOSTING.md)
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
