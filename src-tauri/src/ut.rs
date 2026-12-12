//! Universal Tracker logic through the Brigantine bridge.
//!
//! The bridge is a small apworld (`bridge/brigantine_bridge`, embedded in
//! the app) that runs inside the user's own Archipelago install, next to
//! Universal Tracker. Brigantine starts it with
//! `ArchipelagoLauncher.exe "Brigantine Bridge" -- --port N --token T`; it
//! connects back to 127.0.0.1:N and talks newline-delimited JSON (see
//! `bridge.py`). It never connects to the Archipelago server: Brigantine
//! sends it each slot's items, missing locations, hints and slot_data.
//!
//! One worker thread owns the bridge process and connection. Slots that
//! change are queued and handled in batches, so a burst of received items
//! costs one logic update. Results go out as the `ut-state` event and to the
//! pack host for pin colors.
//!
//! Worlds that publish the player's position (UT's `tracker_world`
//! `location_setting_key` and `location_icon_coords`) get that key watched
//! on the slot's connection; each change bumps the slot's counter in
//! `positions`, and map views ask `ut_position` for their map's points.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use brigantine_ap::{SlotId, UtInput};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;
use crate::commands::CommandError;

pub const EVENT: &str = "ut-state";
/// The bridge apworld, built from `bridge/brigantine_bridge` by build.rs.
pub const APWORLD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/brigantine_bridge.apworld"));
const APWORLD_NAME: &str = "brigantine_bridge.apworld";
const LAUNCHER: &str = "ArchipelagoLauncher.exe";
/// The launcher loads every world before running a component.
const START_TIMEOUT: Duration = Duration::from_secs(90);
/// UT may generate from the Players folder on first track.
const TRACK_TIMEOUT: Duration = Duration::from_secs(300);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(60);
/// Explaining tries every progression item; the bridge stops after 20 s.
const EXPLAIN_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeInstall {
    Missing,
    Outdated,
    Current,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Stopped,
    Starting,
    Ready,
    Failed,
}

/// What the In Logic panel shows about the logic engine.
#[derive(Debug, Clone, Serialize)]
pub struct UtStatus {
    /// The Archipelago folder in use, if one was found.
    pub ap_dir: Option<String>,
    pub ut_installed: bool,
    pub bridge: BridgeInstall,
    pub state: RunState,
    pub error: Option<String>,
    pub ap_version: Option<String>,
    pub ut_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UtLocation {
    pub id: i64,
    pub name: String,
    pub region: String,
    /// Reachable only with the world's glitch logic (sequence break).
    pub glitched: bool,
    pub hinted: bool,
    pub excluded: bool,
}

/// UT's answer for one slot.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SlotLogic {
    pub slot: SlotId,
    pub ok: bool,
    pub error: Option<String>,
    /// Traceback or generator output, for bug reports.
    pub detail: Option<String>,
    /// UT needs the slot's YAML in the Players folder.
    pub needs_yaml: bool,
    pub locations: Vec<UtLocation>,
    /// Unchecked locations UT can't reach yet.
    pub out_of_logic: Vec<UtLocation>,
    /// Locations already checked.
    pub checked: Vec<UtLocation>,
    pub events: Vec<String>,
    pub regions: Vec<String>,
    /// (entrance, region) pairs leading somewhere not yet known.
    pub unconnected: Vec<(String, String)>,
    pub messages: Vec<String>,
    /// Go mode: "in" when the goal is in logic, "break" with sequence breaks.
    pub goal: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UtSnapshot {
    pub status: UtStatus,
    pub slots: BTreeMap<SlotId, SlotLogic>,
    /// Slots whose world shows the player's position, with a counter that
    /// goes up whenever the position changes.
    pub positions: BTreeMap<SlotId, u64>,
}

/// Where the player is on one map, as the world's `location_icon_coords`
/// gives it; `icon` is a path in the pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionPoint {
    pub x: f64,
    pub y: f64,
    pub icon: String,
}

enum Job {
    /// A slot's items, checks, hints or connection changed.
    Dirty(SlotId),
    Removed(SlotId),
    /// Start (or restart) the bridge, then update every slot.
    Start,
    Stop,
    /// Re-read the install (after installing the bridge or a new folder).
    Refresh,
    /// Why a location is or is not in logic, answered on `reply`.
    Explain {
        slot: SlotId,
        location: i64,
        reply: mpsc::Sender<Result<Value, String>>,
    },
    /// The slot (re)connected: its data storage watches start over.
    Connected(SlotId),
    /// A data storage value the slot's connection reported.
    Stored { slot: SlotId, key: String, value: Value },
    /// The player's position on one map, answered on `reply`.
    Position {
        slot: SlotId,
        map: usize,
        reply: mpsc::Sender<Result<Vec<PositionPoint>, String>>,
    },
}

/// A slot's position key, for worlds that have one.
struct PositionWatch {
    game: String,
    key: String,
    value: Value,
}

pub struct UtManager {
    jobs: mpsc::Sender<Job>,
    receiver: Mutex<Option<mpsc::Receiver<Job>>>,
    snapshot: Mutex<UtSnapshot>,
}

impl UtManager {
    pub fn new() -> Self {
        let (jobs, rx) = mpsc::channel();
        Self {
            jobs,
            receiver: Mutex::new(Some(rx)),
            snapshot: Mutex::new(UtSnapshot {
                status: UtStatus {
                    ap_dir: None,
                    ut_installed: false,
                    bridge: BridgeInstall::Missing,
                    state: RunState::Stopped,
                    error: None,
                    ap_version: None,
                    ut_version: None,
                },
                slots: BTreeMap::new(),
                positions: BTreeMap::new(),
            }),
        }
    }

    fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Called by the AP pump when a slot's state changed.
    pub fn slot_changed(&self, id: SlotId) {
        self.send(Job::Dirty(id));
    }

    pub fn slot_connected(&self, id: SlotId) {
        self.send(Job::Connected(id));
    }

    /// Forwards a data storage value, for worlds that show the player's position.
    pub fn stored(&self, slot: SlotId, key: &str, value: &Value) {
        self.send(Job::Stored { slot, key: key.to_owned(), value: value.clone() });
    }

    pub fn slot_removed(&self, id: SlotId) {
        self.send(Job::Removed(id));
    }
}

/// The Archipelago folders to try: the configured one, else the usual
/// install locations.
fn candidate_dirs(configured: &str) -> Vec<PathBuf> {
    if !configured.trim().is_empty() {
        return vec![PathBuf::from(configured.trim())];
    }
    let mut out = vec![PathBuf::from(r"C:\ProgramData\Archipelago")];
    for var in ["LOCALAPPDATA", "ProgramFiles", "USERPROFILE"] {
        if let Some(base) = std::env::var_os(var) {
            out.push(PathBuf::from(base).join("Archipelago"));
        }
    }
    out
}

fn find_ap(configured: &str) -> Option<PathBuf> {
    candidate_dirs(configured).into_iter().find(|d| d.join(LAUNCHER).is_file())
}

fn ut_installed(ap: &Path) -> bool {
    ap.join("custom_worlds").join("tracker.apworld").is_file() || ap.join("lib").join("worlds").join("tracker").is_dir()
}

fn bridge_install(ap: &Path) -> BridgeInstall {
    match std::fs::read(ap.join("custom_worlds").join(APWORLD_NAME)) {
        Ok(bytes) if bytes == APWORLD => BridgeInstall::Current,
        Ok(_) => BridgeInstall::Outdated,
        Err(_) => BridgeInstall::Missing,
    }
}

/// The running bridge.
struct Bridge {
    child: Child,
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_id: u64,
}

impl Bridge {
    fn start(ap: &Path) -> Result<(Self, Value), String> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("could not open a local port: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = format!("{:032x}", rand_token());
        let mut cmd = Command::new(ap.join(LAUNCHER));
        cmd.current_dir(ap)
            .args(["Brigantine Bridge", "--", "--port", &port.to_string(), "--token", &token]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| format!("could not start {LAUNCHER}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + START_TIMEOUT;
        let stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if let Ok(Some(status)) = child.try_wait() {
                        return Err(format!(
                            "the Archipelago launcher exited ({status}) without starting the bridge; see Archipelago's logs/BrigantineBridge*.txt and logs/Launcher*.txt"
                        ));
                    }
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        return Err("the bridge did not start in time".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(format!("bridge connection failed: {e}")),
            }
        };
        stream.set_nonblocking(false).map_err(|e| e.to_string())?;
        let writer = stream.try_clone().map_err(|e| e.to_string())?;
        let mut bridge = Bridge { child, reader: BufReader::new(stream), writer, next_id: 0 };
        let hello = bridge.read(Duration::from_secs(30))?;
        if hello["type"] != "hello" || hello["token"] != json!(token) {
            bridge.stop();
            return Err("an unexpected program answered on the bridge port".into());
        }
        if let Some(e) = hello["error"].as_str() {
            bridge.stop();
            return Err(e.to_owned());
        }
        Ok((bridge, hello))
    }

    fn read(&mut self, timeout: Duration) -> Result<Value, String> {
        self.reader.get_ref().set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => Err("the bridge closed the connection".into()),
            Ok(_) => serde_json::from_str(&line).map_err(|e| format!("bad reply from the bridge: {e}")),
            Err(e) => Err(format!("no reply from the bridge: {e}")),
        }
    }

    fn request(&mut self, mut req: Value, timeout: Duration) -> Result<Value, String> {
        self.next_id += 1;
        req["id"] = json!(self.next_id);
        let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).map_err(|e| format!("bridge write failed: {e}"))?;
        loop {
            let reply = self.read(timeout)?;
            if reply["id"] == json!(self.next_id) {
                return Ok(reply);
            }
        }
    }

    fn stop(mut self) {
        let _ = self.writer.write_all(b"{\"cmd\":\"quit\"}\n");
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
        std::thread::sleep(Duration::from_millis(200));
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

/// Unpredictable enough to stop another local program from posing as the
/// bridge: time, process id and a stack address, mixed.
fn rand_token() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let mut out = 0u128;
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        h.write_u32(std::process::id());
        out = (out << 64) | u128::from(h.finish());
    }
    out
}

/// What a slot was tracked with; a change means tracking it again.
#[derive(PartialEq)]
struct TrackKey {
    game: String,
    slot_name: String,
    slot: i64,
    team: i64,
    slot_data: Value,
}

struct Worker {
    app: AppHandle,
    bridge: Option<Bridge>,
    tracked: HashMap<SlotId, TrackKey>,
    /// Per slot: the world's position key, or None when it has none.
    positions: HashMap<SlotId, Option<PositionWatch>>,
    /// Starting failed: don't retry on every change, only when asked.
    gave_up: bool,
}

impl Worker {
    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    fn configured_dir(&self) -> String {
        self.state().profile.lock().unwrap().load_settings().map(|s| s.archipelago_dir).unwrap_or_default()
    }

    fn emit(&self) {
        let snap = self.state().ut.snapshot.lock().unwrap().clone();
        let _ = self.app.emit(EVENT, &snap);
    }

    fn set_status(&self, f: impl FnOnce(&mut UtStatus)) {
        f(&mut self.state().ut.snapshot.lock().unwrap().status);
        self.emit();
    }

    /// Re-reads the install and returns the Archipelago folder if usable.
    fn refresh(&self) -> Option<PathBuf> {
        let ap = find_ap(&self.configured_dir());
        self.set_status(|s| {
            s.ap_dir = ap.as_ref().map(|p| p.display().to_string());
            s.ut_installed = ap.as_deref().is_some_and(ut_installed);
            s.bridge = ap.as_deref().map_or(BridgeInstall::Missing, bridge_install);
        });
        ap.filter(|p| ut_installed(p) && bridge_install(p) == BridgeInstall::Current)
    }

    fn stop(&mut self) {
        if let Some(b) = self.bridge.take() {
            b.stop();
        }
        self.tracked.clear();
        self.set_status(|s| s.state = RunState::Stopped);
    }

    fn start(&mut self) -> bool {
        self.stop();
        let Some(ap) = self.refresh() else {
            self.set_status(|s| s.error = None);
            return false;
        };
        self.set_status(|s| {
            s.state = RunState::Starting;
            s.error = None;
        });
        match Bridge::start(&ap) {
            Ok((bridge, hello)) => {
                self.bridge = Some(bridge);
                self.gave_up = false;
                self.set_status(|s| {
                    s.state = RunState::Ready;
                    s.ap_version = hello["ap_version"].as_str().map(str::to_owned);
                    s.ut_version = hello["ut_version"].as_str().map(str::to_owned);
                });
                true
            }
            Err(e) => {
                log::warn!("UT bridge: {e}");
                self.gave_up = true;
                self.set_status(|s| {
                    s.state = RunState::Failed;
                    s.error = Some(e);
                });
                false
            }
        }
    }

    fn fail_bridge(&mut self, e: String) {
        log::warn!("UT bridge: {e}");
        if let Some(b) = self.bridge.take() {
            b.stop();
        }
        self.tracked.clear();
        self.gave_up = true;
        self.set_status(|s| {
            s.state = RunState::Failed;
            s.error = Some(e);
        });
    }

    fn store(&self, logic: SlotLogic) {
        let id = logic.slot;
        let (in_logic, glitched): (Vec<i64>, Vec<i64>) = {
            let mut a = Vec::new();
            let mut b = Vec::new();
            for l in &logic.locations {
                if l.glitched { b.push(l.id) } else { a.push(l.id) }
            }
            (a, b)
        };
        let ok = logic.ok;
        self.state().ut.snapshot.lock().unwrap().slots.insert(id, logic);
        self.state().packs.ut_logic(id, ok.then_some((in_logic, glitched)));
        self.emit();
    }

    fn update_slot(&mut self, id: SlotId) {
        let Some(input) = self.state().ap.ut_input(id) else { return };
        if self.bridge.is_none() {
            if self.gave_up || !self.start() {
                return;
            }
        }
        if !self.positions.contains_key(&id) {
            self.watch_position(id, &input);
        }
        let key = TrackKey {
            game: input.game.clone(),
            slot_name: input.slot_name.clone(),
            slot: input.slot,
            team: input.team,
            slot_data: input.slot_data.clone(),
        };
        if self.tracked.get(&id) != Some(&key) {
            let req = json!({
                "cmd": "track", "key": id.to_string(), "game": input.game, "slot_name": input.slot_name,
                "slot": input.slot, "team": input.team, "slot_data": input.slot_data,
            });
            let reply = match self.bridge.as_mut().unwrap().request(req, TRACK_TIMEOUT) {
                Ok(r) => r,
                Err(e) => return self.fail_bridge(e),
            };
            if reply["ok"] != json!(true) {
                self.tracked.remove(&id);
                return self.store(SlotLogic {
                    slot: id,
                    ok: false,
                    error: reply["error"].as_str().map(str::to_owned),
                    detail: reply["detail"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
                    needs_yaml: reply["needs_yaml"] == json!(true),
                    ..Default::default()
                });
            }
            self.tracked.insert(id, key);
        }
        let reply = match self.bridge.as_mut().unwrap().request(update_request(id, &input), UPDATE_TIMEOUT) {
            Ok(r) => r,
            Err(e) => return self.fail_bridge(e),
        };
        let strings = |v: &Value| -> Vec<String> {
            v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
        };
        let logic = SlotLogic {
            slot: id,
            ok: reply["ok"] == json!(true),
            error: reply["error"].as_str().map(str::to_owned),
            detail: reply["detail"].as_str().map(str::to_owned),
            needs_yaml: false,
            locations: serde_json::from_value(reply["locations"].clone()).unwrap_or_default(),
            out_of_logic: serde_json::from_value(reply["out_of_logic"].clone()).unwrap_or_default(),
            checked: serde_json::from_value(reply["checked"].clone()).unwrap_or_default(),
            events: strings(&reply["events"]),
            regions: strings(&reply["regions"]),
            unconnected: serde_json::from_value(reply["unconnected"].clone()).unwrap_or_default(),
            messages: strings(&reply["messages"]),
            goal: reply["goal"].as_str().map(str::to_owned),
        };
        self.store(logic);
    }

    /// Asks the bridge for the world's position key and watches it on the
    /// slot's connection. Needs only the world class, not a generated slot.
    fn watch_position(&mut self, id: SlotId, input: &UtInput) {
        let req = json!({"cmd": "position_key", "game": input.game, "slot": input.slot, "team": input.team});
        let reply = match self.bridge.as_mut().unwrap().request(req, UPDATE_TIMEOUT) {
            Ok(r) => r,
            Err(e) => return self.fail_bridge(e),
        };
        let key = reply["key"].as_str().filter(|_| reply["ok"] == json!(true)).map(str::to_owned);
        if let Some(key) = &key {
            let ap = &self.state().ap;
            for msg in [
                brigantine_ap::protocol::ClientMessage::SetNotify { keys: vec![key.clone()] },
                brigantine_ap::protocol::ClientMessage::Get { keys: vec![key.clone()] },
            ] {
                if let Err(e) = ap.send_to(id, msg) {
                    log::debug!("position key not watched: {e:?}");
                }
            }
        }
        let has = key.is_some();
        self.positions.insert(id, key.map(|key| PositionWatch { game: input.game.clone(), key, value: Value::Null }));
        // The world is asked even before the key is first set, like UT does.
        if has {
            self.state().ut.snapshot.lock().unwrap().positions.entry(id).or_insert(0);
            self.emit();
        }
    }

    fn stored(&mut self, slot: SlotId, key: &str, value: Value) {
        let Some(Some(w)) = self.positions.get_mut(&slot) else { return };
        if w.key != key || w.value == value {
            return;
        }
        w.value = value;
        *self.state().ut.snapshot.lock().unwrap().positions.entry(slot).or_insert(0) += 1;
        self.emit();
    }

    fn position(&mut self, slot: SlotId, map: usize) -> Result<Vec<PositionPoint>, String> {
        let Some(Some(w)) = self.positions.get(&slot) else { return Ok(Vec::new()) };
        let req = json!({"cmd": "position", "game": w.game, "map": map, "value": w.value});
        let Some(bridge) = self.bridge.as_mut() else {
            return Err("Universal Tracker is not running.".into());
        };
        match bridge.request(req, UPDATE_TIMEOUT) {
            Ok(r) if r["ok"] == json!(true) => serde_json::from_value(r["points"].clone()).map_err(|e| e.to_string()),
            Ok(r) => Err(r["error"].as_str().unwrap_or("The world could not place the player.").to_owned()),
            Err(e) => {
                self.fail_bridge(e.clone());
                Err(e)
            }
        }
    }

    fn forget_position(&mut self, id: SlotId) {
        self.positions.remove(&id);
        if self.state().ut.snapshot.lock().unwrap().positions.remove(&id).is_some() {
            self.emit();
        }
    }

    fn explain(&mut self, slot: SlotId, location: i64) -> Result<Value, String> {
        if !self.tracked.contains_key(&slot) {
            return Err("Universal Tracker is not tracking this slot.".into());
        }
        let Some(bridge) = self.bridge.as_mut() else {
            return Err("Universal Tracker is not running.".into());
        };
        let req = json!({"cmd": "explain", "key": slot.to_string(), "location": location});
        match bridge.request(req, EXPLAIN_TIMEOUT) {
            Ok(r) if r["ok"] == json!(true) => Ok(r),
            Ok(r) => Err(r["error"].as_str().unwrap_or("Universal Tracker could not explain this location.").to_owned()),
            Err(e) => {
                self.fail_bridge(e.clone());
                Err(e)
            }
        }
    }

    fn run(mut self, rx: mpsc::Receiver<Job>) {
        self.refresh();
        while let Ok(first) = rx.recv() {
            // Take everything queued, so bursts become one pass.
            let mut jobs = vec![first];
            while let Ok(j) = rx.try_recv() {
                jobs.push(j);
            }
            let mut dirty = BTreeSet::new();
            let mut explains = Vec::new();
            let mut positions = Vec::new();
            for job in jobs {
                match job {
                    Job::Dirty(id) => {
                        dirty.insert(id);
                    }
                    Job::Removed(id) => {
                        dirty.remove(&id);
                        self.forget_position(id);
                        if self.tracked.remove(&id).is_some() {
                            if let Some(b) = self.bridge.as_mut() {
                                let _ = b.request(json!({"cmd": "untrack", "key": id.to_string()}), UPDATE_TIMEOUT);
                            }
                        }
                        self.state().ut.snapshot.lock().unwrap().slots.remove(&id);
                        self.state().packs.ut_logic(id, None);
                        self.emit();
                    }
                    Job::Start => {
                        self.gave_up = false;
                        if self.start() {
                            dirty.extend(self.state().ap.connected_slot_ids());
                        }
                    }
                    Job::Stop => self.stop(),
                    Job::Refresh => {
                        self.refresh();
                    }
                    Job::Explain { slot, location, reply } => explains.push((slot, location, reply)),
                    Job::Connected(id) => self.forget_position(id),
                    Job::Stored { slot, key, value } => self.stored(slot, &key, value),
                    Job::Position { slot, map, reply } => positions.push((slot, map, reply)),
                }
            }
            for id in dirty {
                self.update_slot(id);
            }
            // After the updates, so explanations use the latest state.
            for (slot, location, reply) in explains {
                let _ = reply.send(self.explain(slot, location));
            }
            for (slot, map, reply) in positions {
                let _ = reply.send(self.position(slot, map));
            }
        }
        self.stop();
    }
}

fn update_request(id: SlotId, input: &UtInput) -> Value {
    json!({
        "cmd": "update",
        "key": id.to_string(),
        "items": input.items,
        "missing": input.missing,
        "checked": input.checked,
        "hints": input.hints.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(),
    })
}

/// Starts the worker thread that owns the bridge.
pub fn start_worker(app: AppHandle, state: &AppState) {
    let rx = state.ut.receiver.lock().unwrap().take().expect("UT worker started twice");
    let worker = Worker { app, bridge: None, tracked: HashMap::new(), positions: HashMap::new(), gave_up: false };
    std::thread::Builder::new()
        .name("ut-bridge".into())
        .spawn(move || worker.run(rx))
        .expect("could not start the UT worker thread");
}

#[tauri::command]
pub fn ut_snapshot(state: State<'_, AppState>) -> UtSnapshot {
    state.ut.snapshot.lock().unwrap().clone()
}

/// Copies the bridge apworld into the Archipelago install's custom_worlds.
#[tauri::command]
pub fn ut_install_bridge(state: State<'_, AppState>) -> Result<(), CommandError> {
    let configured = state.profile.lock().unwrap().load_settings().map(|s| s.archipelago_dir).unwrap_or_default();
    let ap = find_ap(&configured).ok_or_else(|| CommandError::msg("no Archipelago install found"))?;
    let dir = ap.join("custom_worlds");
    std::fs::create_dir_all(&dir).map_err(|e| CommandError::msg(format!("{}: {e}", dir.display())))?;
    let path = dir.join(APWORLD_NAME);
    std::fs::write(&path, APWORLD).map_err(|e| CommandError::msg(format!("could not write {}: {e}", path.display())))?;
    state.ut.send(Job::Start);
    Ok(())
}

/// (Re)starts the bridge and recomputes every connected slot.
#[tauri::command]
pub fn ut_start(state: State<'_, AppState>) {
    state.ut.send(Job::Start);
}

#[tauri::command]
pub fn ut_stop(state: State<'_, AppState>) {
    state.ut.send(Job::Stop);
}

/// Why a slot's location is or is not in logic, from Universal Tracker.
#[tauri::command]
pub async fn ut_explain(state: State<'_, AppState>, slot: SlotId, location: i64) -> Result<Value, CommandError> {
    let (tx, rx) = mpsc::channel();
    state.ut.send(Job::Explain { slot, location, reply: tx });
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(EXPLAIN_TIMEOUT + Duration::from_secs(30)))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(|_| CommandError::msg("Universal Tracker did not answer."))?
        .map_err(CommandError::msg)
}

/// Where the slot's player is on one of the pack's maps (by index in the
/// pack's maps), for worlds that publish it.
#[tauri::command]
pub async fn ut_position(state: State<'_, AppState>, slot: SlotId, map: usize) -> Result<Vec<PositionPoint>, CommandError> {
    let (tx, rx) = mpsc::channel();
    state.ut.send(Job::Position { slot, map, reply: tx });
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(UPDATE_TIMEOUT + Duration::from_secs(30)))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(|_| CommandError::msg("Universal Tracker did not answer."))?
        .map_err(CommandError::msg)
}

/// Re-reads the install, e.g. after the Archipelago folder setting changed.
#[tauri::command]
pub fn ut_refresh(state: State<'_, AppState>) {
    state.ut.send(Job::Refresh);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_apworld_has_the_package() {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(APWORLD)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_owned()).collect();
        assert!(names.contains(&"brigantine_bridge/__init__.py".to_owned()), "{names:?}");
        assert!(names.contains(&"brigantine_bridge/bridge.py".to_owned()));
        assert!(names.contains(&"brigantine_bridge/archipelago.json".to_owned()));
    }

    #[test]
    fn configured_dir_wins() {
        assert_eq!(candidate_dirs(" D:/AP "), vec![PathBuf::from("D:/AP")]);
        assert!(candidate_dirs("").len() > 1);
    }

    #[test]
    fn tokens_differ() {
        assert_ne!(rand_token(), rand_token());
    }
}
