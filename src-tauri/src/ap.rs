//! Bridges the Archipelago session to the frontend: commands to connect,
//! chat and update hints, and a pump task that applies connection events to
//! the session and emits the resulting UI events as `ap-event`.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use brigantine_ap::{
    ConnEvent, ConnHandle, ConnectParams, DataPackageCache, Session, SlotId, Snapshot, TrackerEvent, UiEvent,
    connection,
    observe::{self, ObserveHandle, Progress},
    protocol::{ClientMessage, HintStatus, client_tags},
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc;

use crate::{AppState, commands::CommandError};

pub const EVENT: &str = "ap-event";
pub const PROGRESS_EVENT: &str = "ap-progress";

struct SlotConn {
    params: ConnectParams,
    handle: Option<ConnHandle>,
    /// Bumped on every (re)connect; events from older attempts are dropped
    /// so a late "disconnected" cannot overwrite a fresh connection's state.
    generation: u32,
}

type Tagged = (SlotId, u32, ConnEvent);

pub struct ApManager {
    cache: Arc<DataPackageCache>,
    uuid: String,
    session: Mutex<Session>,
    conns: Mutex<HashMap<SlotId, SlotConn>>,
    next_id: AtomicU32,
    events: mpsc::UnboundedSender<Tagged>,
    /// Taken by [`start_pump`].
    receiver: Mutex<Option<mpsc::UnboundedReceiver<Tagged>>>,
    /// Tracker logins to other players' slots, by (team, slot).
    observers: Mutex<HashMap<(i64, i64), ObserveHandle>>,
    /// Their last progress, by (team, slot).
    progress: Mutex<HashMap<(i64, i64), Progress>>,
}

impl ApManager {
    pub fn new(cache: DataPackageCache, uuid: String) -> Self {
        let cache = Arc::new(cache);
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            session: Mutex::new(Session::new(cache.clone())),
            cache,
            uuid,
            conns: Mutex::new(HashMap::new()),
            next_id: AtomicU32::new(1),
            events: tx,
            receiver: Mutex::new(Some(rx)),
            observers: Mutex::new(HashMap::new()),
            progress: Mutex::new(HashMap::new()),
        }
    }

    /// Connected slots and their games, for pack autotracking.
    pub(crate) fn tracker_slots(&self) -> Vec<(SlotId, String)> {
        let s = self.session.lock().unwrap();
        s.slot_ids()
            .into_iter()
            .filter(|id| s.is_connected(*id))
            .filter_map(|id| s.slot_game(id).map(|g| (id, g)))
            .collect()
    }

    pub(crate) fn ut_input(&self, id: SlotId) -> Option<brigantine_ap::UtInput> {
        self.session.lock().unwrap().ut_input(id)
    }

    pub(crate) fn own_locations(&self, id: SlotId, ids: &[i64]) -> Vec<(i64, String, bool)> {
        self.session.lock().unwrap().own_locations(id, ids)
    }

    pub(crate) fn connected_slot_ids(&self) -> Vec<SlotId> {
        let s = self.session.lock().unwrap();
        s.slot_ids().into_iter().filter(|id| s.is_connected(*id)).collect()
    }

    pub(crate) fn tracker_replay(&self, id: SlotId) -> Vec<brigantine_ap::TrackerEvent> {
        self.session.lock().unwrap().tracker_replay(id)
    }

    pub fn foreign_hint_views(&self, hints: &[(i64, brigantine_ap::protocol::Hint)]) -> Vec<brigantine_ap::session::HintView> {
        self.session.lock().unwrap().foreign_hint_views(hints)
    }

    pub(crate) fn send_to(&self, id: SlotId, msg: ClientMessage) -> Result<(), CommandError> {
        let conns = self.conns.lock().unwrap();
        match conns.get(&id).and_then(|c| c.handle.as_ref()) {
            Some(h) => {
                h.send(msg);
                Ok(())
            }
            None => Err(CommandError::msg("that slot is not connected")),
        }
    }

    fn start(&self, id: SlotId) {
        // A slot the session already knows got in before: keep retrying it.
        let was_connected = self.session.lock().unwrap().slot_game(id).is_some();
        let mut conns = self.conns.lock().unwrap();
        if let Some(c) = conns.get_mut(&id) {
            c.generation += 1;
            let (tx, generation) = (self.events.clone(), c.generation);
            let sink: connection::EventSink = Arc::new(move |e| {
                let _ = tx.send((id, generation, e));
            });
            c.handle = Some(connection::spawn(
                c.params.clone(),
                self.cache.clone(),
                sink,
                was_connected,
            ));
        }
    }

    fn is_current(&self, id: SlotId, generation: u32) -> bool {
        self.conns
            .lock()
            .unwrap()
            .get(&id)
            .is_some_and(|c| c.generation == generation)
    }
}

/// Applies connection events to the session and forwards UI events.
pub fn start_pump(app: AppHandle, state: &AppState) {
    let mut rx = state
        .ap
        .receiver
        .lock()
        .unwrap()
        .take()
        .expect("pump started twice");
    tauri::async_runtime::spawn(async move {
        while let Some((id, generation, event)) = rx.recv().await {
            let state = app.state::<AppState>();
            if !state.ap.is_current(id, generation) {
                continue;
            }
            let applied = state.ap.session.lock().unwrap().apply(id, event);
            for (slot, msg) in applied.outgoing {
                let _ = state.ap.send_to(slot, msg);
            }
            for ui in &applied.ui {
                let _ = app.emit(EVENT, ui);
            }
            // UT needs items, checks, hints and slot_data.
            let hints_changed = applied.ui.iter().any(|e| matches!(e, UiEvent::Hints { .. }));
            let ut_relevant = applied
                .tracker
                .iter()
                .any(|e| !matches!(e, TrackerEvent::Retrieved { .. } | TrackerEvent::SetReply { .. } | TrackerEvent::Bounced { .. }));
            // Before the update below, so a reconnect watches the
            // position key again.
            for e in &applied.tracker {
                match e {
                    TrackerEvent::Connected { .. } => state.ut.slot_connected(id),
                    TrackerEvent::Retrieved { keys, .. } => {
                        for (k, v) in keys {
                            state.ut.stored(id, k, v);
                        }
                    }
                    TrackerEvent::SetReply { key, value, .. } => state.ut.stored(id, key, value),
                    _ => {}
                }
            }
            if hints_changed || ut_relevant {
                state.ut.slot_changed(id);
            }
            state.packs.tracker_events(applied.tracker);
        }
    });
}

fn emit_all(app: &AppHandle, events: impl IntoIterator<Item = UiEvent>) {
    for e in events {
        let _ = app.emit(EVENT, &e);
    }
}

/// Normalized server address, for comparing slots' servers.
fn same_server(a: &str, b: &str) -> bool {
    connection::candidate_urls(a) == connection::candidate_urls(b)
}

#[tauri::command]
pub fn ap_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.ap.session.lock().unwrap().snapshot()
}

/// Adds a slot and starts connecting it. Returns its id.
#[tauri::command]
pub async fn ap_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    server: String,
    slot: String,
    password: String,
    me: bool,
) -> Result<SlotId, CommandError> {
    add_slot(&app, &state, server, slot, password, me)
}

/// Marks a slot as one the user plays, or not. Returns a fresh snapshot,
/// since past messages are marked again to match.
#[tauri::command]
pub fn ap_set_me(state: State<'_, AppState>, id: SlotId, me: bool) -> Snapshot {
    let mut session = state.ap.session.lock().unwrap();
    session.set_me(id, me);
    session.snapshot()
}

/// Connects the profile's saved slots marked auto-connect, once at startup.
/// They log in without a password; a room that needs one shows the error on
/// the slot, and the user can connect it from the bar as before.
pub fn auto_connect(app: AppHandle) {
    let settings = {
        let state = app.state::<AppState>();
        let profile = state.profile.lock().unwrap();
        match profile.load_settings() {
            Ok(s) => s,
            Err(e) => {
                log::warn!("auto-connect: could not read settings: {e}");
                return;
            }
        }
    };
    if settings.server.trim().is_empty() {
        return;
    }
    let slots: Vec<(String, bool)> = settings.connections.into_iter().filter(|c| c.auto_connect).map(|c| (c.slot, c.me)).collect();
    if slots.is_empty() {
        return;
    }
    // On the async runtime, where the connections run.
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        for (slot, me) in slots {
            if let Err(e) = add_slot(&app, &state, settings.server.clone(), slot.clone(), String::new(), me) {
                log::warn!("auto-connect {slot}: {e:?}");
            }
        }
    });
}

fn add_slot(
    app: &AppHandle,
    state: &AppState,
    server: String,
    slot: String,
    password: String,
    me: bool,
) -> Result<SlotId, CommandError> {
    let (server, slot) = (server.trim().to_owned(), slot.trim().to_owned());
    if server.is_empty() || slot.is_empty() {
        return Err(CommandError::msg("enter a server address and a slot name"));
    }
    {
        let conns = state.ap.conns.lock().unwrap();
        if let Some(other) = conns
            .values()
            .find(|c| !same_server(&c.params.server, &server))
        {
            return Err(CommandError::msg(format!(
                "already connected to {}; remove those slots to switch servers",
                other.params.server
            )));
        }
        if conns
            .values()
            .any(|c| c.params.slot.eq_ignore_ascii_case(&slot))
        {
            return Err(CommandError::msg(format!(
                "slot \"{slot}\" is already added"
            )));
        }
    }
    let id = state.ap.next_id.fetch_add(1, Ordering::Relaxed);
    let params = ConnectParams {
        server,
        slot: slot.clone(),
        password,
        uuid: state.ap.uuid.clone(),
        tags: client_tags(),
        expected_seed: None,
    };
    state.ap.conns.lock().unwrap().insert(
        id,
        SlotConn {
            params,
            handle: None,
            generation: 0,
        },
    );
    let added = state.ap.session.lock().unwrap().add_slot(id, &slot, me);
    emit_all(app, [added]);
    state.ap.start(id);
    Ok(id)
}

#[tauri::command]
pub fn ap_disconnect(state: State<'_, AppState>, id: SlotId) {
    if let Some(c) = state.ap.conns.lock().unwrap().get_mut(&id) {
        if let Some(h) = c.handle.take() {
            h.close();
        }
    }
}

#[tauri::command]
pub async fn ap_reconnect(state: State<'_, AppState>, id: SlotId) -> Result<(), CommandError> {
    {
        let mut conns = state.ap.conns.lock().unwrap();
        let c = conns
            .get_mut(&id)
            .ok_or_else(|| CommandError::msg("unknown slot"))?;
        if let Some(h) = c.handle.take() {
            h.close();
        }
    }
    state.ap.start(id);
    Ok(())
}

/// Moves every slot to a new server address and connects them again, for a
/// room that came back on another port. Tracker logins to other players are
/// dropped; the Tracker panel asks for them again once a slot is back.
#[tauri::command]
pub async fn ap_set_server(state: State<'_, AppState>, server: String) -> Result<(), CommandError> {
    let server = server.trim().to_owned();
    if server.is_empty() {
        return Err(CommandError::msg("enter a server address"));
    }
    let ids: Vec<SlotId> = {
        let mut conns = state.ap.conns.lock().unwrap();
        for c in conns.values_mut() {
            if let Some(h) = c.handle.take() {
                h.close();
            }
            c.params.server = server.clone();
        }
        conns.keys().copied().collect()
    };
    state.ap.observers.lock().unwrap().clear();
    state.ap.progress.lock().unwrap().clear();
    for id in ids {
        state.ap.start(id);
    }
    Ok(())
}

#[tauri::command]
pub fn ap_remove(app: AppHandle, state: State<'_, AppState>, id: SlotId) {
    state.ap.conns.lock().unwrap().remove(&id); // dropping the handle closes it
    state.ut.slot_removed(id);
    let events = state.ap.session.lock().unwrap().remove_slot(id);
    // After the session forgets it, so the pack's rebind can't pick it again.
    state.packs.slot_removed(id);
    emit_all(&app, events);
}

#[tauri::command]
pub fn ap_say(state: State<'_, AppState>, id: SlotId, text: String) -> Result<(), CommandError> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Ok(());
    }
    state.ap.send_to(id, ClientMessage::Say { text })
}

#[tauri::command]
pub fn ap_update_hint(
    state: State<'_, AppState>,
    id: SlotId,
    player: i64,
    location: i64,
    status: u8,
) -> Result<(), CommandError> {
    let status = HintStatus::from(status);
    if matches!(status, HintStatus::Found | HintStatus::Other(_)) {
        return Err(CommandError::msg("that hint status cannot be set"));
    }
    state.ap.send_to(
        id,
        ClientMessage::UpdateHint {
            player,
            location,
            status,
        },
    )
}

/// Starts or stops tracker logins to every other player's slot, for their
/// progress. Safe to call again: players already followed are kept, and
/// players who joined the room since are added. Async so the logins start on
/// the async runtime.
#[tauri::command]
pub async fn ap_observe(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> Result<Vec<Progress>, CommandError> {
    let ap = &state.ap;
    if !enabled {
        ap.observers.lock().unwrap().clear();
        ap.progress.lock().unwrap().clear();
        return Ok(Vec::new());
    }
    let server = {
        let conns = ap.conns.lock().unwrap();
        conns.values().find(|c| c.handle.is_some()).map(|c| c.params.server.clone())
    };
    let Some(server) = server else { return Ok(Vec::new()) };
    let others = ap.session.lock().unwrap().other_players();
    let mut observers = ap.observers.lock().unwrap();
    // Players who became the user's own (or left) are dropped.
    observers.retain(|k, _| others.iter().any(|(t, s, _)| (*t, *s) == *k));
    ap.progress.lock().unwrap().retain(|k, _| others.iter().any(|(t, s, _)| (*t, *s) == *k));
    for (team, slot, name) in others {
        if observers.contains_key(&(team, slot)) {
            continue;
        }
        let app = app.clone();
        let sink: observe::ProgressSink = Arc::new(move |p: Progress| {
            let state = app.state::<AppState>();
            state.ap.progress.lock().unwrap().insert((p.team, p.slot), p.clone());
            let _ = app.emit(PROGRESS_EVENT, &p);
        });
        let h = observe::observe(server.clone(), team, slot, name, ap.uuid.clone(), sink);
        observers.insert((team, slot), h);
    }
    let list = ap.progress.lock().unwrap().values().cloned().collect();
    Ok(list)
}
