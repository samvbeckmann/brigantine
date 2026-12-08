//! Tauri commands called from the frontend (`src/lib/backend.ts`).

use brigantine_core::{ProfileError, ProfileInfo, Settings};
use serde::Serialize;
use tauri::{State, WebviewWindow};

use crate::{AppState, window_title};

/// Errors cross the IPC boundary as plain messages.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct CommandError(String);

impl CommandError {
    pub fn msg(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl From<ProfileError> for CommandError {
    fn from(e: ProfileError) -> Self {
        Self(e.to_string())
    }
}

impl From<tauri::Error> for CommandError {
    fn from(e: tauri::Error) -> Self {
        Self(e.to_string())
    }
}

type CmdResult<T> = Result<T, CommandError>;

#[derive(Debug, Serialize)]
pub struct SessionInfo {
    profile: String,
    profiles: Vec<ProfileInfo>,
    settings: Settings,
}

fn session(state: &AppState) -> CmdResult<SessionInfo> {
    let profile = state.profile.lock().unwrap();
    Ok(SessionInfo {
        profile: profile.name().to_owned(),
        profiles: state.store.list()?,
        settings: profile.load_settings()?,
    })
}

#[tauri::command]
pub fn get_session(state: State<'_, AppState>) -> CmdResult<SessionInfo> {
    session(&state)
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CmdResult<()> {
    Ok(state.profile.lock().unwrap().save_settings(&settings)?)
}

#[tauri::command]
pub fn load_layout(state: State<'_, AppState>) -> CmdResult<Option<serde_json::Value>> {
    Ok(state.profile.lock().unwrap().load_layout()?)
}

#[tauri::command]
pub fn save_layout(state: State<'_, AppState>, layout: serde_json::Value) -> CmdResult<()> {
    Ok(state.profile.lock().unwrap().save_layout(&layout)?)
}

#[tauri::command]
pub fn reset_layout(state: State<'_, AppState>) -> CmdResult<()> {
    Ok(state.profile.lock().unwrap().reset_layout()?)
}

#[tauri::command]
pub fn create_profile(
    state: State<'_, AppState>,
    name: String,
    fork_from: Option<String>,
) -> CmdResult<SessionInfo> {
    state.store.create(&name, fork_from.as_deref())?;
    session(&state)
}

/// Makes `name` the active profile. The frontend reloads its layout and
/// settings afterwards.
#[tauri::command]
pub fn switch_profile(
    state: State<'_, AppState>,
    window: WebviewWindow,
    name: String,
) -> CmdResult<SessionInfo> {
    let next = state.store.open(&name)?;
    state.store.set_last_used(next.name())?;
    *state.profile.lock().unwrap() = next;
    window.set_title(&window_title(&name))?;
    session(&state)
}

#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, name: String) -> CmdResult<SessionInfo> {
    let active = state.profile.lock().unwrap().name().to_owned();
    state.store.delete(&name, &active)?;
    session(&state)
}
