//! The loaded PopTracker pack: a host thread running its scripts, commands
//! for the map and item panels, autotracking from an Archipelago slot, and
//! the `pack:` URL scheme that serves the pack's images.
//!
//! The Lua runtime cannot leave the thread it was made on, so one thread
//! owns it and everything else sends it jobs. After each change the host
//! emits `pack-state` with what changed (items, marks, logic levels).
//!
//! Image URLs look like `http://pack.localhost/<generation>/<path>` (on
//! Windows; `pack://localhost/...` elsewhere). The generation changes with
//! every load, so the webview never shows a cached image from another pack.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, mpsc};

use brigantine_ap::{SlotId, TrackerEvent, protocol::ClientMessage};
use brigantine_core::fsutil;
use brigantine_pack::{
    ApInfo, ApPlayer, Button, ItemDef, Library, LocationDef, MapDef, Outgoing, PackFiles, PackInfo, Pin, Runtime,
    SavedState, SectionDef, library,
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Emitter, Manager, State, UriSchemeContext, UriSchemeResponder};

use crate::AppState;
use crate::commands::CommandError;

type CmdResult<T> = Result<T, CommandError>;
type Job = Box<dyn FnOnce(&mut Host) + Send>;

pub const STATE_EVENT: &str = "pack-state";
pub const HINT_EVENT: &str = "pack-hint";

pub struct PackManager {
    own_dir: PathBuf,
    generation: AtomicU32,
    /// Files of the loaded pack, for serving images.
    files: Mutex<Option<(u32, PackFiles)>>,
    jobs: mpsc::Sender<Job>,
    /// Taken by [`start_host`].
    receiver: Mutex<Option<mpsc::Receiver<Job>>>,
}

impl PackManager {
    pub fn new(own_dir: PathBuf) -> Self {
        let (jobs, rx) = mpsc::channel();
        Self { own_dir, generation: AtomicU32::new(0), files: Mutex::new(None), jobs, receiver: Mutex::new(Some(rx)) }
    }

    fn dirs(&self) -> Vec<PathBuf> {
        library::default_dirs(&self.own_dir)
    }

    fn files_for(&self, generation: u32) -> Option<PackFiles> {
        let f = self.files.lock().unwrap();
        f.as_ref().filter(|(g, _)| *g == generation).map(|(_, f)| f.clone())
    }

    fn send(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            log::error!("pack host thread is gone");
        }
    }

    /// Runs `f` on the host thread and waits for its result.
    async fn run<T: Send + 'static>(&self, f: impl FnOnce(&mut Host) -> T + Send + 'static) -> CmdResult<T> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.send(Box::new(move |h| {
            let _ = tx.send(f(h));
        }));
        rx.await.map_err(|_| CommandError::msg("the pack host stopped"))
    }

    /// Universal Tracker's result for a slot: (in logic, glitched) location
    /// ids, or `None` when UT has nothing usable for it.
    pub fn ut_logic(&self, slot: SlotId, logic: Option<(Vec<i64>, Vec<i64>)>) {
        self.send(Box::new(move |h| {
            match logic {
                Some((a, b)) => {
                    h.ut.insert(slot, (a.into_iter().collect(), b.into_iter().collect()));
                }
                None => {
                    h.ut.remove(&slot);
                }
            }
            if h.loaded.as_ref().is_some_and(|l| l.bound == Some(slot)) {
                h.after_change(false);
            }
        }));
    }

    /// Hands Archipelago events to the pack (from the AP pump).
    pub fn tracker_events(&self, events: Vec<TrackerEvent>) {
        if !events.is_empty() {
            self.send(Box::new(move |h| {
                for e in events {
                    h.on_event(e);
                }
                h.after_change(false);
            }));
        }
    }
}

/// Starts the thread that owns the pack runtime.
pub fn start_host(app: AppHandle, state: &AppState) {
    let rx = state.packs.receiver.lock().unwrap().take().expect("pack host started twice");
    std::thread::Builder::new()
        .name("pack-host".into())
        .spawn(move || {
            let mut host = Host { app, loaded: None, ut: HashMap::new() };
            while let Ok(job) = rx.recv() {
                // A panicking script binding must not take the host down.
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut host))).is_err() {
                    log::error!("pack job panicked; closing the pack");
                    host.loaded = None;
                }
            }
        })
        .expect("could not start the pack host thread");
}

struct Loaded {
    rt: Runtime,
    generation: u32,
    /// Where this profile keeps the manual state for this pack.
    save_path: PathBuf,
    /// The slot the user picked to track, or `None` to follow the first
    /// slot playing the pack's game.
    choice: Option<SlotId>,
    bound: Option<SlotId>,
    logic: LogicSource,
}

/// Where pin colours come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogicSource {
    /// Universal Tracker when it has results for the tracked slot and the
    /// pack maps AP locations to its sections; else the pack's own rules.
    Auto,
    Pack,
    Ut,
}

type UtSets = (HashSet<i64>, HashSet<i64>);

pub struct Host {
    app: AppHandle,
    loaded: Option<Loaded>,
    /// Universal Tracker results per slot.
    ut: HashMap<SlotId, UtSets>,
}

/// Everything the frontend needs to draw a pack.
#[derive(Serialize)]
struct PackView<'a> {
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
    warnings: Vec<String>,
}

fn game_matches(pack_game: &str, game: &str) -> bool {
    !pack_game.is_empty() && pack_game.trim().eq_ignore_ascii_case(game.trim())
}

impl Loaded {
    fn view(&self, ut: &HashMap<SlotId, UtSets>) -> Value {
        let c = self.rt.core();
        let p = &c.pack;
        let mut v = serde_json::to_value(PackView {
            generation: self.generation,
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
            warnings: p.all_warnings(),
        })
        .unwrap_or(Value::Null);
        drop(c);
        v["dynamic"] = self.dynamic(ut);
        v
    }

    fn dynamic(&self, ut: &HashMap<SlotId, UtSets>) -> Value {
        let mut d = self.rt.dyn_state();
        d["generation"] = json!(self.generation);
        d["choice"] = json!(self.choice);
        d["bound"] = json!(self.bound);
        let mapped = self.rt.location_mapping().len();
        let result = self.bound.and_then(|b| ut.get(&b));
        let use_ut = match self.logic {
            LogicSource::Pack => false,
            LogicSource::Auto | LogicSource::Ut => result.is_some() && mapped > 0,
        };
        if use_ut {
            let (a, b) = result.unwrap();
            d["levels"] = serde_json::to_value(self.rt.ut_levels(a, b)).unwrap_or(Value::Null);
        }
        d["logic"] = json!({
            "source": self.logic,
            "active": if use_ut { "ut" } else { "pack" },
            "ut_available": result.is_some(),
            "mapped_locations": mapped,
        });
        d
    }

    fn save(&self) {
        let saved = self.rt.saved();
        match serde_json::to_vec_pretty(&saved) {
            Ok(bytes) => {
                if let Err(e) = fsutil::write_atomic(&self.save_path, &bytes) {
                    log::warn!("could not save tracker state to {}: {e}", self.save_path.display());
                }
            }
            Err(e) => log::warn!("could not serialize tracker state: {e}"),
        }
    }
}

fn apply(rt: &Runtime, e: TrackerEvent) {
    match e {
        TrackerEvent::Connected {
            team, slot, slot_data, checked, missing, players, item_names, location_names, ..
        } => {
            let info = ApInfo {
                connected: true,
                team,
                slot,
                players: players.into_iter().map(|(slot, alias, game)| ApPlayer { slot, alias, game }).collect(),
                item_names,
                location_names,
                checked,
                missing,
            };
            rt.ap_connected(info, &slot_data);
        }
        TrackerEvent::Items { start, items, .. } => rt.ap_items(start, &items),
        TrackerEvent::Locations { ids, .. } => rt.ap_locations(&ids),
        TrackerEvent::Retrieved { keys, .. } => {
            for (k, v) in keys {
                rt.ap_retrieved(&k, &v);
            }
        }
        TrackerEvent::SetReply { key, value, original, .. } => rt.ap_set_reply(&key, &value, &original),
        TrackerEvent::Bounced { data, .. } => rt.ap_bounced(&data),
        TrackerEvent::Disconnected { .. } => rt.ap_disconnected(),
    }
}

fn event_slot(e: &TrackerEvent) -> SlotId {
    match e {
        TrackerEvent::Connected { slot_id, .. }
        | TrackerEvent::Items { slot_id, .. }
        | TrackerEvent::Locations { slot_id, .. }
        | TrackerEvent::Retrieved { slot_id, .. }
        | TrackerEvent::SetReply { slot_id, .. }
        | TrackerEvent::Bounced { slot_id, .. }
        | TrackerEvent::Disconnected { slot_id } => *slot_id,
    }
}

impl Host {
    fn on_event(&mut self, e: TrackerEvent) {
        let Some(l) = self.loaded.as_mut() else { return };
        let id = event_slot(&e);
        if let TrackerEvent::Connected { game, .. } = &e {
            let wanted = match l.choice {
                Some(c) => c == id,
                None => {
                    l.bound.is_none_or(|b| b == id) && game_matches(&l.rt.core().pack.info.game_name, game)
                }
            };
            if !wanted {
                return;
            }
            l.bound = Some(id);
        } else if l.bound != Some(id) {
            return;
        }
        apply(&l.rt, e);
    }

    /// Binds to the chosen slot, or the first connected one playing the
    /// pack's game, replaying what that slot already knows.
    fn rebind(&mut self) {
        let Some(l) = self.loaded.as_mut() else { return };
        let state = self.app.state::<AppState>();
        let slots = state.ap.tracker_slots();
        let game = l.rt.core().pack.info.game_name.clone();
        let target = match l.choice {
            Some(c) => slots.iter().find(|(id, _)| *id == c).map(|(id, _)| *id),
            None => slots.iter().find(|(_, g)| game_matches(&game, g)).map(|(id, _)| *id),
        };
        if target == l.bound {
            return;
        }
        if l.bound.is_some() {
            l.rt.ap_disconnected();
        }
        l.bound = target;
        if let Some(id) = target {
            for e in state.ap.tracker_replay(id) {
                apply(&l.rt, e);
            }
        }
    }

    /// Sends script requests to the server, UI hints and the new state to
    /// the frontend.
    fn after_change(&mut self, save: bool) {
        let Some(l) = self.loaded.as_ref() else { return };
        if save {
            l.save();
        }
        if let Some(id) = l.bound {
            let state = self.app.state::<AppState>();
            for out in l.rt.take_outgoing() {
                let msg = match out {
                    Outgoing::Get(keys) => ClientMessage::Get { keys },
                    Outgoing::SetNotify(keys) => ClientMessage::SetNotify { keys },
                };
                if let Err(e) = state.ap.send_to(id, msg) {
                    log::debug!("pack request not sent: {e:?}");
                }
            }
        } else {
            l.rt.take_outgoing();
        }
        for (name, value) in l.rt.take_ui_hints() {
            let _ = self.app.emit(HINT_EVENT, json!({ "name": name, "value": value }));
        }
        let _ = self.app.emit(STATE_EVENT, l.dynamic(&self.ut));
    }

    fn with_loaded<T>(&mut self, save: bool, f: impl FnOnce(&Runtime) -> T) -> CmdResult<T> {
        let l = self.loaded.as_ref().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
        let out = f(&l.rt);
        self.after_change(save);
        Ok(out)
    }
}

/// File name for a pack's saved state: its uid with anything unsafe replaced.
fn state_file(dir: &std::path::Path, uid: &str) -> PathBuf {
    let safe: String = uid
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' })
        .collect();
    dir.join("packs").join(format!("{safe}.json"))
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
    let profile_dir = state.profile.lock().unwrap().dir().to_owned();
    let generation = state.packs.generation.fetch_add(1, Ordering::Relaxed) + 1;
    let result = state
        .packs
        .run(move |h| -> CmdResult<(Value, PackFiles)> {
            h.loaded = None;
            let rt = Runtime::open(path.as_ref(), &variant).map_err(|e| CommandError::msg(e.to_string()))?;
            let save_path = state_file(&profile_dir, &rt.core().pack.info.uid);
            if let Ok(Some(text)) = fsutil::read_optional(&save_path) {
                match serde_json::from_str::<SavedState>(&text) {
                    Ok(saved) => rt.restore(&saved),
                    Err(e) => log::warn!("ignoring unreadable {}: {e}", save_path.display()),
                }
            }
            let files = rt.core().pack.files();
            h.loaded = Some(Loaded { rt, generation, save_path, choice: None, bound: None, logic: LogicSource::Auto });
            h.rebind();
            h.after_change(false);
            let l = h.loaded.as_ref().expect("just loaded");
            Ok((l.view(&h.ut), files))
        })
        .await??;
    *state.packs.files.lock().unwrap() = Some((generation, result.1));
    Ok(result.0)
}

#[tauri::command]
pub async fn pack_current(state: State<'_, AppState>) -> CmdResult<Option<Value>> {
    state.packs.run(|h| h.loaded.as_ref().map(|l| l.view(&h.ut))).await
}

#[tauri::command]
pub async fn pack_close(state: State<'_, AppState>) -> CmdResult<()> {
    *state.packs.files.lock().unwrap() = None;
    state.packs.run(|h| h.loaded = None).await
}

#[tauri::command]
pub async fn pack_click_item(state: State<'_, AppState>, index: usize, button: Button) -> CmdResult<()> {
    state.packs.run(move |h| h.with_loaded(true, |rt| rt.click_item(index, button))).await?
}

#[tauri::command]
pub async fn pack_click_lua_item(state: State<'_, AppState>, index: usize, button: Button) -> CmdResult<()> {
    state.packs.run(move |h| h.with_loaded(true, |rt| rt.click_lua_item(index, button))).await?
}

#[tauri::command]
pub async fn pack_set_section(state: State<'_, AppState>, index: usize, available: i64) -> CmdResult<()> {
    state.packs.run(move |h| h.with_loaded(true, |rt| rt.set_section(index, available))).await?
}

#[tauri::command]
pub async fn pack_toggle_hosted(state: State<'_, AppState>, index: usize) -> CmdResult<()> {
    state.packs.run(move |h| h.with_loaded(true, |rt| rt.toggle_hosted(index))).await?
}

/// Forgets every manual mark for the loaded pack in this profile, then
/// replays the tracked slot, if any.
#[tauri::command]
pub async fn pack_reset(state: State<'_, AppState>) -> CmdResult<()> {
    state
        .packs
        .run(|h| -> CmdResult<()> {
            let l = h.loaded.as_mut().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
            l.rt.reset();
            l.save();
            l.bound = None;
            h.rebind();
            h.after_change(false);
            Ok(())
        })
        .await?
}

/// Picks the slot to track: `None` follows the slot playing the pack's game.
#[tauri::command]
pub async fn pack_bind(state: State<'_, AppState>, slot: Option<SlotId>) -> CmdResult<()> {
    state
        .packs
        .run(move |h| -> CmdResult<()> {
            let l = h.loaded.as_mut().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
            l.choice = slot;
            h.rebind();
            h.after_change(false);
            Ok(())
        })
        .await?
}

/// Chooses where pin colours come from.
#[tauri::command]
pub async fn pack_set_logic(state: State<'_, AppState>, source: LogicSource) -> CmdResult<()> {
    state
        .packs
        .run(move |h| -> CmdResult<()> {
            let l = h.loaded.as_mut().ok_or_else(|| CommandError::msg("no pack is loaded"))?;
            l.logic = source;
            h.after_change(false);
            Ok(())
        })
        .await?
}

/// What the pack's scripts printed, and their errors.
/// An Archipelago location behind a pack section.
#[derive(Debug, Serialize)]
pub struct SectionLocation {
    id: i64,
    name: String,
    checked: bool,
}

#[derive(Debug, Serialize)]
pub struct SectionLocations {
    /// The tracked slot the locations belong to.
    slot: Option<SlotId>,
    /// Section index → its locations, through the pack's LOCATION_MAPPING.
    sections: HashMap<usize, Vec<SectionLocation>>,
}

/// The tracked slot's locations behind some sections, for hinting them.
#[tauri::command]
pub async fn pack_section_locations(state: State<'_, AppState>, sections: Vec<usize>) -> CmdResult<SectionLocations> {
    let (slot, ids) = state
        .packs
        .run(move |h| {
            let Some(l) = h.loaded.as_ref() else { return (None, HashMap::new()) };
            let want: HashSet<usize> = sections.into_iter().collect();
            let mut ids: HashMap<usize, Vec<i64>> = HashMap::new();
            for (id, secs) in l.rt.location_mapping().iter() {
                for s in secs.iter().filter(|s| want.contains(s)) {
                    ids.entry(*s).or_default().push(*id);
                }
            }
            (l.bound, ids)
        })
        .await?;
    let mut out = SectionLocations { slot, sections: HashMap::new() };
    if let Some(slot) = slot {
        for (sec, mut list) in ids {
            list.sort_unstable();
            list.dedup();
            let locs = state.ap.own_locations(slot, &list);
            if !locs.is_empty() {
                out.sections.insert(
                    sec,
                    locs.into_iter().map(|(id, name, checked)| SectionLocation { id, name, checked }).collect(),
                );
            }
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn pack_log(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    state.packs.run(|h| h.loaded.as_ref().map(|l| l.rt.log_lines()).unwrap_or_default()).await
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
    let Some(files) = state.packs.files_for(generation) else { return not_found() };
    // Images are served from image-like files only, never scripts.
    let kind = mime(file);
    if !kind.starts_with("image/") {
        return not_found();
    }
    match files.read(file) {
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

    #[test]
    fn games_match_loosely() {
        assert!(game_matches("Clair Obscur Expedition 33", "clair obscur expedition 33"));
        assert!(!game_matches("", "Anything"));
    }
}
