//! Updates from the project's GitHub releases (`plugins.updater` in
//! tauri.conf.json). A release's `latest.json` names the newest version and
//! its installer, which must be signed with the key whose public half is in
//! the config. `scripts/publish-release.ps1` makes both.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

use crate::commands::CommandError;

/// The update last found, for `update_install`.
#[derive(Default)]
pub struct FoundUpdate(Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct AppVersion {
    version: String,
    /// Whether this copy can update itself.
    updates: bool,
}

#[derive(Serialize)]
pub struct NewVersion {
    version: String,
    notes: Option<String>,
}

/// Development builds never look for real updates, which would replace the
/// installed app. BRIGANTINE_TEST_UPDATES="<latest.json address> <public
/// key>" gives them a test source, whose installer is checked but not run.
#[cfg(debug_assertions)]
fn updater(app: &AppHandle) -> Result<Option<Updater>, Error> {
    let Ok(source) = std::env::var("BRIGANTINE_TEST_UPDATES") else {
        return Ok(None);
    };
    let Some((url, key)) = source.split_once(' ') else {
        return Ok(None);
    };
    app.updater_builder().endpoints(vec![url.parse()?])?.pubkey(key).build().map(Some)
}

#[cfg(not(debug_assertions))]
fn updater(app: &AppHandle) -> Result<Option<Updater>, Error> {
    // Without a key nothing could be verified, so there is nothing to ask for.
    let config = app.config().plugins.0.get("updater");
    let key = config.and_then(|c| c.get("pubkey")).and_then(|k| k.as_str());
    if key.unwrap_or_default().is_empty() {
        return Ok(None);
    }
    app.updater_builder().build().map(Some)
}

fn failed(e: Error) -> CommandError {
    CommandError::msg(e.to_string())
}

#[tauri::command]
pub fn update_version(app: AppHandle) -> AppVersion {
    AppVersion {
        version: app.package_info().version.to_string(),
        updates: matches!(updater(&app), Ok(Some(_))),
    }
}

/// The newer version there is, if any.
#[tauri::command]
pub async fn update_check(app: AppHandle, found: State<'_, FoundUpdate>) -> Result<Option<NewVersion>, CommandError> {
    let Some(updater) = updater(&app).map_err(failed)? else {
        return Ok(None);
    };
    let update = match updater.check().await {
        Ok(update) => update,
        // Nothing has been released yet.
        Err(Error::ReleaseNotFound) => None,
        Err(e) => return Err(failed(e)),
    };
    let new = update.as_ref().map(|u| NewVersion {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    *found.0.lock().unwrap() = update;
    Ok(new)
}

/// Downloads and verifies the update found, then closes the app to install
/// it; the installer opens the new version. Returns only when it fails.
#[tauri::command]
pub async fn update_install(found: State<'_, FoundUpdate>) -> Result<(), CommandError> {
    let update = found.0.lock().unwrap().clone();
    let Some(update) = update else {
        return Err(CommandError::msg("No update has been found."));
    };
    let installer = update.download(|_, _| {}, || {}).await.map_err(failed)?;
    if cfg!(debug_assertions) {
        return Err(CommandError::msg(format!(
            "Test: {} bytes downloaded and verified, not installed.",
            installer.len()
        )));
    }
    update.install(installer).map_err(failed)
}
