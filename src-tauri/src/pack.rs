//! The loaded PopTracker pack: commands for the map and item panels, and the
//! `pack:` URL scheme that serves the pack's images.
//!
//! Image URLs look like `http://pack.localhost/<generation>/<path>` (on
//! Windows; `pack://localhost/...` elsewhere). The generation changes with
//! every load, so the webview never shows a cached image from another pack.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use brigantine_core::fsutil;
use brigantine_pack::{
    Button, Changes, ItemDef, Library, LocationDef, MapDef, Pack, PackInfo, Pin, SavedState, SectionDef,
    TrackerState, library,
};
use serde::Serialize;
use serde_json::{Map, Value};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, State, UriSchemeContext, UriSchemeResponder};

use crate::AppState;
use crate::commands::CommandError;

type CmdResult<T> = Result<T, CommandError>;

struct Loaded {
    pack: Arc<Pack>,
    state: TrackerState,
    generation: u32,
    /// Where this profile keeps the manual state for this pack.
    save_path: PathBuf,
}

pub struct PackManager {
    own_dir: PathBuf,
    current: Mutex<Option<Loaded>>,
    generation: AtomicU32,
}

impl PackManager {
    pub fn new(own_dir: PathBuf) -> Self {
        Self { own_dir, current: Mutex::new(None), generation: AtomicU32::new(0) }
    }

    fn dirs(&self) -> Vec<PathBuf> {
        library::default_dirs(&self.own_dir)
    }

    /// The pack serving images for `generation`, if it is still loaded.
    fn pack_for(&self, generation: u32) -> Option<Arc<Pack>> {
        let cur = self.current.lock().unwrap();
        cur.as_ref().filter(|l| l.generation == generation).map(|l| l.pack.clone())
    }
}

/// Everything the frontend needs to draw a pack.
#[derive(Serialize)]
pub struct PackView<'a> {
    generation: u32,
    info: &'a PackInfo,
    variant: &'a str,
    items: &'a [ItemDef],
    maps: &'a [MapDef],
    locations: &'a [LocationDef],
    sections: &'a [SectionDef],
    pins: Vec<Pin>,
    layouts: &'a Map<String, Value>,
    classes: &'a Map<String, Value>,
    settings: &'a Value,
    warnings: &'a [String],
    state: &'a TrackerState,
}

fn view(l: &Loaded) -> serde_json::Value {
    let p = &l.pack;
    serde_json::to_value(PackView {
        generation: l.generation,
        info: &p.info,
        variant: &p.variant,
        items: &p.items,
        maps: &p.maps,
        locations: &p.locations.locations,
        sections: &p.locations.sections,
        pins: p.locations.pins(),
        layouts: &p.layouts,
        classes: &p.classes,
        settings: &p.settings,
        warnings: &p.warnings,
        state: &l.state,
    })
    .unwrap_or(Value::Null)
}

/// File name for a pack's saved state: its uid with anything unsafe replaced.
fn state_file(dir: &std::path::Path, uid: &str) -> PathBuf {
    let safe: String = uid
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' })
        .collect();
    dir.join("packs").join(format!("{safe}.json"))
}

fn save(l: &Loaded) {
    let saved = l.state.saved(&l.pack);
    match serde_json::to_vec_pretty(&saved) {
        Ok(bytes) => {
            if let Err(e) = fsutil::write_atomic(&l.save_path, &bytes) {
                log::warn!("could not save tracker state to {}: {e}", l.save_path.display());
            }
        }
        Err(e) => log::warn!("could not serialize tracker state: {e}"),
    }
}

#[tauri::command]
pub async fn pack_library(state: State<'_, AppState>) -> CmdResult<Library> {
    let dirs = state.packs.dirs();
    tauri::async_runtime::spawn_blocking(move || brigantine_pack::scan_library(&dirs))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))
}

#[tauri::command]
pub async fn pack_open(state: State<'_, AppState>, path: String, variant: String) -> CmdResult<Value> {
    let pack = tauri::async_runtime::spawn_blocking(move || Pack::open(path.as_ref(), &variant))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(|e| CommandError::msg(e.to_string()))?;
    let profile_dir = state.profile.lock().unwrap().dir().to_owned();
    let save_path = state_file(&profile_dir, &pack.info.uid);
    let mut tracker = TrackerState::new(&pack);
    if let Ok(Some(text)) = fsutil::read_optional(&save_path) {
        match serde_json::from_str::<SavedState>(&text) {
            Ok(saved) => tracker.restore(&pack, &saved),
            Err(e) => log::warn!("ignoring unreadable {}: {e}", save_path.display()),
        }
    }
    let generation = state.packs.generation.fetch_add(1, Ordering::Relaxed) + 1;
    let loaded = Loaded { pack: Arc::new(pack), state: tracker, generation, save_path };
    let out = view(&loaded);
    *state.packs.current.lock().unwrap() = Some(loaded);
    Ok(out)
}

#[tauri::command]
pub fn pack_current(state: State<'_, AppState>) -> Option<Value> {
    state.packs.current.lock().unwrap().as_ref().map(view)
}

#[tauri::command]
pub fn pack_close(state: State<'_, AppState>) {
    *state.packs.current.lock().unwrap() = None;
}

fn change(state: &AppState, f: impl FnOnce(&Pack, &mut TrackerState) -> Changes) -> CmdResult<Changes> {
    let mut cur = state.packs.current.lock().unwrap();
    let l = cur.as_mut().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
    let pack = l.pack.clone();
    let ch = f(&pack, &mut l.state);
    if !ch.items.is_empty() || !ch.sections.is_empty() {
        save(l);
    }
    Ok(ch)
}

#[tauri::command]
pub fn pack_click_item(state: State<'_, AppState>, index: usize, button: Button) -> CmdResult<Changes> {
    change(&state, |p, s| s.click_item(p, index, button))
}

#[tauri::command]
pub fn pack_set_section(state: State<'_, AppState>, index: usize, available: i64) -> CmdResult<Changes> {
    change(&state, |p, s| s.set_section(p, index, available))
}

#[tauri::command]
pub fn pack_toggle_hosted(state: State<'_, AppState>, index: usize) -> CmdResult<Changes> {
    change(&state, |p, s| s.toggle_hosted(p, index))
}

/// Forgets every manual mark for the loaded pack in this profile.
#[tauri::command]
pub fn pack_reset(state: State<'_, AppState>) -> CmdResult<TrackerState> {
    let mut cur = state.packs.current.lock().unwrap();
    let l = cur.as_mut().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
    l.state = TrackerState::new(&l.pack);
    save(l);
    Ok(l.state.clone())
}

// --------------------------------------------------------------- images

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

fn respond(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let not_found = || Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap();
    let path = percent_decode(request.uri().path());
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let (Some(generation), Some(file)) = (parts.next(), parts.next()) else { return not_found() };
    let Ok(generation) = generation.parse::<u32>() else { return not_found() };
    let state = app.state::<AppState>();
    let Some(pack) = state.packs.pack_for(generation) else { return not_found() };
    // Images are served from image-like files only, never scripts.
    let kind = mime(file);
    if !kind.starts_with("image/") {
        return not_found();
    }
    match pack.read(file) {
        Some(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, kind)
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(bytes)
            .unwrap(),
        None => not_found(),
    }
}

/// Handler for the `pack` URI scheme. Reads happen off the main thread.
pub fn protocol(ctx: UriSchemeContext<'_, tauri::Wry>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    std::thread::spawn(move || responder.respond(respond(&app, &request)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_paths() {
        assert_eq!(percent_decode("/3/images/a%20b.png"), "/3/images/a b.png");
        assert_eq!(percent_decode("/caf%C3%A9.png"), "/café.png");
        assert_eq!(percent_decode("/bad%2"), "/bad%2");
    }

    #[test]
    fn state_files_are_safe() {
        let p = state_file(std::path::Path::new("x"), "a/b:c");
        assert_eq!(p, std::path::Path::new("x").join("packs").join("a_b_c.json"));
    }
}
