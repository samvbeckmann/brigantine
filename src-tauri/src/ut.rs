//! Universal Tracker logic for the app, through `brigantine-ut`.
//!
//! The engine lives in the `brigantine-ut` crate, shared with the relay.
//! This module is the app's host for it: it reads the Archipelago folder
//! from the profile, takes each slot's input from the AP session, watches
//! data storage keys on the slot's connection, emits the snapshot to the
//! window as `ut-state`, and hands pin logic to the pack host.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use brigantine_ap::{SlotId, UtInput, protocol::ClientMessage};
use brigantine_ut::{EXPLAIN_TIMEOUT, Host, PositionPoint, UPDATE_TIMEOUT, UtSnapshot};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;
use crate::commands::CommandError;

pub use brigantine_ut::UtManager;

pub const EVENT: &str = "ut-state";

struct AppHost {
    app: AppHandle,
}

impl AppHost {
    fn state(&self) -> State<'_, AppState> {
        self.app.state::<AppState>()
    }
}

impl Host for AppHost {
    fn archipelago_dir(&self) -> String {
        configured_dir(&self.state())
    }

    fn ut_input(&self, slot: SlotId) -> Option<UtInput> {
        self.state().ap.ut_input(slot)
    }

    fn connected_slots(&self) -> Vec<SlotId> {
        self.state().ap.connected_slot_ids()
    }

    fn watch_key(&self, slot: SlotId, key: &str) {
        let ap = &self.state().ap;
        for msg in [ClientMessage::SetNotify { keys: vec![key.to_owned()] }, ClientMessage::Get { keys: vec![key.to_owned()] }] {
            if let Err(e) = ap.send_to(slot, msg) {
                log::debug!("position key not watched: {e:?}");
            }
        }
    }

    fn changed(&self, snapshot: &UtSnapshot) {
        let _ = self.app.emit(EVENT, snapshot);
    }

    fn logic(&self, slot: SlotId, logic: Option<(Vec<i64>, Vec<i64>)>) {
        self.state().packs.ut_logic(slot, logic);
    }
}

fn configured_dir(state: &AppState) -> String {
    state.profile.lock().unwrap().load_settings().map(|s| s.archipelago_dir).unwrap_or_default()
}

/// Starts the worker thread that owns the bridge.
pub fn start_worker(app: AppHandle, state: &AppState) {
    state.ut.start_worker(Arc::new(AppHost { app }));
}

/// Waits off the async runtime for the worker's answer.
async fn answer<T: Send + 'static>(rx: mpsc::Receiver<Result<T, String>>, wait: Duration) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(wait))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(|_| CommandError::msg("Universal Tracker did not answer."))?
        .map_err(CommandError::msg)
}

#[tauri::command]
pub fn ut_snapshot(state: State<'_, AppState>) -> UtSnapshot {
    state.ut.snapshot()
}

/// Copies the bridge apworld into the Archipelago install's custom_worlds.
#[tauri::command]
pub fn ut_install_bridge(state: State<'_, AppState>) -> Result<(), CommandError> {
    let python = brigantine_ut::install::default_python();
    state.ut.install_bridge(&configured_dir(&state), &python).map(|_| ()).map_err(CommandError::msg)
}

/// (Re)starts the bridge and recomputes every connected slot.
#[tauri::command]
pub fn ut_start(state: State<'_, AppState>) {
    state.ut.start();
}

#[tauri::command]
pub fn ut_stop(state: State<'_, AppState>) {
    state.ut.stop();
}

/// Why a slot's location is or is not in logic, from Universal Tracker.
#[tauri::command]
pub async fn ut_explain(state: State<'_, AppState>, slot: SlotId, location: i64) -> Result<Value, CommandError> {
    answer(state.ut.explain(slot, location), EXPLAIN_TIMEOUT + Duration::from_secs(30)).await
}

/// How many checks one more of an item would put in logic for a slot.
#[tauri::command]
pub async fn ut_opens(state: State<'_, AppState>, slot: SlotId, item: String) -> Result<u64, CommandError> {
    answer(state.ut.opens(slot, item), EXPLAIN_TIMEOUT + UPDATE_TIMEOUT).await
}

/// Where the slot's player is on one of the pack's maps (by index in the
/// pack's maps), for worlds that publish it.
#[tauri::command]
pub async fn ut_position(state: State<'_, AppState>, slot: SlotId, map: usize) -> Result<Vec<PositionPoint>, CommandError> {
    answer(state.ut.position(slot, map), UPDATE_TIMEOUT + Duration::from_secs(30)).await
}

/// Re-reads the install, e.g. after the Archipelago folder setting changed.
#[tauri::command]
pub fn ut_refresh(state: State<'_, AppState>) {
    state.ut.refresh();
}
