//! Universal Tracker logic through the Brigantine bridge.
//!
//! The bridge is a small apworld (`bridge/brigantine_bridge`, embedded here)
//! that runs inside an Archipelago install, next to Universal Tracker. It is
//! started as `<launcher> "Brigantine Bridge" -- --port N --token T`, connects
//! back to 127.0.0.1:N and talks newline-delimited JSON (see `bridge.py`). It
//! never connects to the Archipelago server: the host sends it each slot's
//! items, missing locations, hints and slot_data.
//!
//! One worker thread owns the bridge process and connection. Slots that
//! change are queued and handled in batches, so a burst of received items
//! costs one logic update. Results go to the [`Host`]: the app emits them to
//! its window and its pack host; the relay records and serves them.
//!
//! Worlds that publish the player's position (UT's `tracker_world`
//! `location_setting_key` and `location_icon_coords`) get that key watched
//! on the slot's connection; each change bumps the slot's counter in
//! `positions`, and callers ask [`UtManager::position`] for a map's points.

mod bridge;
pub mod install;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use brigantine_ap::{SlotId, UtInput};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bridge::Bridge;
pub use install::{APWORLD, Launch};

/// UT may generate from the Players folder on first track.
const TRACK_TIMEOUT: Duration = Duration::from_secs(300);
pub const UPDATE_TIMEOUT: Duration = Duration::from_secs(60);
/// Explaining tries every progression item; the bridge stops after 20 s.
pub const EXPLAIN_TIMEOUT: Duration = Duration::from_secs(90);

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

/// The state of the logic engine.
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

/// What the engine needs from the program it runs in. Called from the
/// worker thread.
pub trait Host: Send + Sync + 'static {
    /// The configured Archipelago folder; empty to look in the usual places.
    fn archipelago_dir(&self) -> String;
    /// The Python that runs a source checkout's `Launcher.py`.
    fn python(&self) -> String {
        install::default_python()
    }
    /// What UT needs for a slot, while it is connected.
    fn ut_input(&self, slot: SlotId) -> Option<UtInput>;
    /// Every connected slot, to update after the bridge (re)starts.
    fn connected_slots(&self) -> Vec<SlotId>;
    /// Watch a data storage key on the slot's connection (SetNotify, then
    /// Get), and pass its values to [`UtManager::stored`].
    fn watch_key(&self, slot: SlotId, key: &str);
    /// The snapshot changed.
    fn changed(&self, snapshot: &UtSnapshot);
    /// A slot's logic: (in logic, sequence breaks) ids, or None when it has
    /// none (failed, removed).
    fn logic(&self, _slot: SlotId, _logic: Option<(Vec<i64>, Vec<i64>)>) {}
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
    /// How many checks one more of an item would put in logic, answered on
    /// `reply`.
    Opens {
        slot: SlotId,
        item: String,
        reply: mpsc::Sender<Result<u64, String>>,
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

/// The handle the host keeps: queues work for the worker and holds the
/// latest snapshot.
pub struct UtManager {
    jobs: mpsc::Sender<Job>,
    receiver: Mutex<Option<mpsc::Receiver<Job>>>,
    snapshot: Arc<Mutex<UtSnapshot>>,
}

impl Default for UtManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UtManager {
    pub fn new() -> Self {
        let (jobs, rx) = mpsc::channel();
        Self {
            jobs,
            receiver: Mutex::new(Some(rx)),
            snapshot: Arc::new(Mutex::new(UtSnapshot {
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
            })),
        }
    }

    /// Starts the worker thread that owns the bridge. Call once.
    pub fn start_worker(&self, host: Arc<dyn Host>) {
        let rx = self.receiver.lock().unwrap().take().expect("UT worker started twice");
        let worker = Worker {
            host,
            snapshot: self.snapshot.clone(),
            bridge: None,
            tracked: HashMap::new(),
            positions: HashMap::new(),
            gave_up: false,
        };
        std::thread::Builder::new()
            .name("ut-bridge".into())
            .spawn(move || worker.run(rx))
            .expect("could not start the UT worker thread");
    }

    fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    pub fn snapshot(&self) -> UtSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    /// One slot's latest logic, without copying everyone's.
    pub fn slot_logic(&self, id: SlotId) -> Option<SlotLogic> {
        self.snapshot.lock().unwrap().slots.get(&id).cloned()
    }

    /// A slot's items, checks, hints or connection changed.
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

    /// (Re)starts the bridge and recomputes every connected slot.
    pub fn start(&self) {
        self.send(Job::Start);
    }

    pub fn stop(&self) {
        self.send(Job::Stop);
    }

    /// Re-reads the install, e.g. after the Archipelago folder changed.
    pub fn refresh(&self) {
        self.send(Job::Refresh);
    }

    /// Copies the bridge apworld into the install found from
    /// `configured_dir`, then (re)starts the bridge.
    pub fn install_bridge(&self, configured_dir: &str, python: &str) -> Result<PathBuf, String> {
        let launch = install::find_ap(configured_dir, python).ok_or("no Archipelago install found")?;
        let path = install::install_bridge(&launch.dir)?;
        self.start();
        Ok(path)
    }

    /// Why a slot's location is or is not in logic. Answered on the
    /// returned channel, within [`EXPLAIN_TIMEOUT`] of the worker reaching it.
    pub fn explain(&self, slot: SlotId, location: i64) -> mpsc::Receiver<Result<Value, String>> {
        let (reply, rx) = mpsc::channel();
        self.send(Job::Explain { slot, location, reply });
        rx
    }

    /// How many more checks would be in logic if the slot had one more of an
    /// item. Everything else waiting goes first, so ask one at a time.
    pub fn opens(&self, slot: SlotId, item: String) -> mpsc::Receiver<Result<u64, String>> {
        let (reply, rx) = mpsc::channel();
        self.send(Job::Opens { slot, item, reply });
        rx
    }

    /// Where the slot's player is on one of the pack's maps (by index in the
    /// pack's maps), for worlds that publish it.
    pub fn position(&self, slot: SlotId, map: usize) -> mpsc::Receiver<Result<Vec<PositionPoint>, String>> {
        let (reply, rx) = mpsc::channel();
        self.send(Job::Position { slot, map, reply });
        rx
    }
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
    host: Arc<dyn Host>,
    snapshot: Arc<Mutex<UtSnapshot>>,
    bridge: Option<Bridge>,
    tracked: HashMap<SlotId, TrackKey>,
    /// Per slot: the world's position key, or None when it has none.
    positions: HashMap<SlotId, Option<PositionWatch>>,
    /// Starting failed: don't retry on every change, only when asked.
    gave_up: bool,
}

impl Worker {
    fn emit(&self) {
        let snap = self.snapshot.lock().unwrap().clone();
        self.host.changed(&snap);
    }

    fn set_status(&self, f: impl FnOnce(&mut UtStatus)) {
        f(&mut self.snapshot.lock().unwrap().status);
        self.emit();
    }

    /// Re-reads the install and returns its launcher if usable.
    fn refresh(&self) -> Option<Launch> {
        let launch = install::find_ap(&self.host.archipelago_dir(), &self.host.python());
        let dir = launch.as_ref().map(|l| l.dir.clone());
        self.set_status(|s| {
            s.ap_dir = dir.as_ref().map(|p| p.display().to_string());
            s.ut_installed = dir.as_deref().is_some_and(install::ut_installed);
            s.bridge = dir.as_deref().map_or(BridgeInstall::Missing, install::bridge_install);
        });
        launch.filter(|l| install::ut_installed(&l.dir) && install::bridge_install(&l.dir) == BridgeInstall::Current)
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
        let Some(launch) = self.refresh() else {
            self.set_status(|s| s.error = None);
            return false;
        };
        self.set_status(|s| {
            s.state = RunState::Starting;
            s.error = None;
        });
        match Bridge::start(&launch) {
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
        let (mut in_logic, mut glitched) = (Vec::new(), Vec::new());
        for l in &logic.locations {
            if l.glitched { glitched.push(l.id) } else { in_logic.push(l.id) }
        }
        let ok = logic.ok;
        self.snapshot.lock().unwrap().slots.insert(id, logic);
        self.host.logic(id, ok.then_some((in_logic, glitched)));
        self.emit();
    }

    fn update_slot(&mut self, id: SlotId) {
        let Some(input) = self.host.ut_input(id) else { return };
        if self.bridge.is_none() && (self.gave_up || !self.start()) {
            return;
        }
        if !self.positions.contains_key(&id) {
            self.watch_position(id, &input);
            if self.bridge.is_none() {
                return;
            }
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
        self.store(logic_from_reply(id, &reply));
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
            self.host.watch_key(id, key);
        }
        let has = key.is_some();
        self.positions.insert(id, key.map(|key| PositionWatch { game: input.game.clone(), key, value: Value::Null }));
        // The world is asked even before the key is first set, like UT does.
        if has {
            self.snapshot.lock().unwrap().positions.entry(id).or_insert(0);
            self.emit();
        }
    }

    fn stored(&mut self, slot: SlotId, key: &str, value: Value) {
        let Some(Some(w)) = self.positions.get_mut(&slot) else { return };
        if w.key != key || w.value == value {
            return;
        }
        w.value = value;
        *self.snapshot.lock().unwrap().positions.entry(slot).or_insert(0) += 1;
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
        if self.snapshot.lock().unwrap().positions.remove(&id).is_some() {
            self.emit();
        }
    }

    fn explain(&mut self, slot: SlotId, location: i64) -> Result<Value, String> {
        let req = json!({"cmd": "explain", "key": slot.to_string(), "location": location});
        self.ask(slot, req, EXPLAIN_TIMEOUT, "Universal Tracker could not explain this location.")
    }

    fn opens(&mut self, slot: SlotId, item: &str) -> Result<u64, String> {
        let req = json!({"cmd": "opens", "key": slot.to_string(), "item": item});
        let r = self.ask(slot, req, UPDATE_TIMEOUT, "Universal Tracker could not try this item.")?;
        r["opens"].as_u64().ok_or_else(|| "The bridge gave no count.".into())
    }

    /// Asks the bridge about a tracked slot; `failed` is the error when it
    /// gives none of its own.
    fn ask(&mut self, slot: SlotId, req: Value, timeout: Duration, failed: &str) -> Result<Value, String> {
        if !self.tracked.contains_key(&slot) {
            return Err("Universal Tracker is not tracking this slot.".into());
        }
        let Some(bridge) = self.bridge.as_mut() else {
            return Err("Universal Tracker is not running.".into());
        };
        match bridge.request(req, timeout) {
            Ok(r) if r["ok"] == json!(true) => Ok(r),
            Ok(r) => Err(r["error"].as_str().unwrap_or(failed).to_owned()),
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
            let mut opens = Vec::new();
            for job in jobs {
                match job {
                    Job::Dirty(id) => {
                        dirty.insert(id);
                    }
                    Job::Removed(id) => {
                        dirty.remove(&id);
                        self.forget_position(id);
                        if self.tracked.remove(&id).is_some()
                            && let Some(b) = self.bridge.as_mut()
                        {
                            let _ = b.request(json!({"cmd": "untrack", "key": id.to_string()}), UPDATE_TIMEOUT);
                        }
                        self.snapshot.lock().unwrap().slots.remove(&id);
                        self.host.logic(id, None);
                        self.emit();
                    }
                    Job::Start => {
                        self.gave_up = false;
                        if self.start() {
                            dirty.extend(self.host.connected_slots());
                        }
                    }
                    Job::Stop => self.stop(),
                    Job::Refresh => {
                        self.refresh();
                    }
                    Job::Explain { slot, location, reply } => explains.push((slot, location, reply)),
                    Job::Opens { slot, item, reply } => opens.push((slot, item, reply)),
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
            for (slot, item, reply) in opens {
                let _ = reply.send(self.opens(slot, &item));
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

fn logic_from_reply(id: SlotId, reply: &Value) -> SlotLogic {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
    };
    SlotLogic {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_update_reply() {
        let reply = json!({
            "ok": true,
            "locations": [{"id": 1, "name": "A", "region": "R", "glitched": false, "hinted": true, "excluded": false}],
            "out_of_logic": [], "checked": [],
            "events": ["E"], "regions": ["R"], "unconnected": [["Door", "R"]], "messages": [],
            "goal": "in",
        });
        let l = logic_from_reply(3, &reply);
        assert!(l.ok);
        assert_eq!(l.slot, 3);
        assert_eq!(l.locations.len(), 1);
        assert!(l.locations[0].hinted);
        assert_eq!(l.unconnected, vec![("Door".to_owned(), "R".to_owned())]);
        assert_eq!(l.goal.as_deref(), Some("in"));
    }

    #[test]
    fn snapshot_keeps_its_shape() {
        // The app's window reads this JSON; keep the field names stable.
        let v = serde_json::to_value(UtManager::new().snapshot()).unwrap();
        assert_eq!(v["status"]["state"], "stopped");
        assert_eq!(v["status"]["bridge"], "missing");
        assert!(v["slots"].is_object() && v["positions"].is_object());
    }
}
