//! Multiworld progress from an Archipelago web host's tracker API, for the
//! overview panel. The user pastes the room's address; we read
//! `/api/room_status/<room>` for the tracker id, then `/api/tracker/<id>`
//! (checks done, client status, activity) and, once per tracker,
//! `/api/static_tracker/<id>` (location totals).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::AppState;
use crate::commands::CommandError;

#[derive(Default)]
pub struct WebTrackerCache {
    /// Tracker id → (team, player) → total locations.
    totals: Mutex<HashMap<String, HashMap<(i64, i64), i64>>>,
}

#[derive(Debug, Serialize)]
pub struct WebPlayer {
    team: i64,
    player: i64,
    checks_done: i64,
    total: Option<i64>,
    status: Option<i64>,
    /// RFC 1123 time of the last activity, as the host gives it.
    last_activity: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WebTracker {
    tracker_url: String,
    players: Vec<WebPlayer>,
}

/// Splits a room or tracker address into the host's base URL and the page.
fn parse(url: &str) -> Result<(String, &'static str, String), String> {
    let url = url.trim().trim_end_matches('/');
    let (scheme, rest) = url
        .split_once("://")
        .filter(|(s, _)| *s == "https" || *s == "http")
        .ok_or("Paste the room's address, starting with https://")?;
    let (host, path) = rest.split_once('/').ok_or("That address has no /room/… part.")?;
    let parts: Vec<&str> = path.split('/').collect();
    for (i, p) in parts.iter().enumerate() {
        let kind = match *p {
            "room" => "room",
            "tracker" | "generic_tracker" => "tracker",
            _ => continue,
        };
        if let Some(id) = parts.get(i + 1).filter(|s| !s.is_empty()) {
            let id = id.split(['?', '#']).next().unwrap_or(id);
            return Ok((format!("{scheme}://{host}"), kind, id.to_owned()));
        }
    }
    Err("Paste the room's address, like https://archipelago.gg/room/…".into())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("Brigantine/", env!("CARGO_PKG_VERSION")))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<Value, String> {
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => "The web host does not know that room or tracker.".to_owned(),
        e => format!("Could not reach the web host: {e}"),
    })?;
    resp.body_mut().read_json::<Value>().map_err(|e| format!("The web host sent something unexpected: {e}"))
}

/// `[{team, player, <field>}]` → (team, player) → value.
fn by_player<'a>(v: &'a Value, list: &str, field: &str) -> HashMap<(i64, i64), &'a Value> {
    v[list]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some(((e["team"].as_i64()?, e["player"].as_i64()?), &e[field])))
        .collect()
}

fn fetch(cache: &WebTrackerCache, url: &str) -> Result<WebTracker, String> {
    let (base, kind, id) = parse(url)?;
    let agent = agent();
    let tracker = if kind == "room" {
        let room = get(&agent, &format!("{base}/api/room_status/{id}"))?;
        room["tracker"].as_str().ok_or("The room has no tracker.")?.to_owned()
    } else {
        id
    };
    let live = get(&agent, &format!("{base}/api/tracker/{tracker}"))?;
    let cached = cache.totals.lock().unwrap().get(&tracker).cloned();
    let totals = match cached {
        Some(t) => t,
        None => {
            let st = get(&agent, &format!("{base}/api/static_tracker/{tracker}"))?;
            let t: HashMap<(i64, i64), i64> = by_player(&st, "player_locations_total", "total_locations")
                .into_iter()
                .filter_map(|(k, v)| Some((k, v.as_i64()?)))
                .collect();
            cache.totals.lock().unwrap().insert(tracker.clone(), t.clone());
            t
        }
    };
    let done = by_player(&live, "player_checks_done", "locations");
    let status = by_player(&live, "player_status", "status");
    let activity = by_player(&live, "activity_timers", "time");
    let mut players: Vec<WebPlayer> = done
        .iter()
        .map(|(&(team, player), locs)| WebPlayer {
            team,
            player,
            checks_done: locs.as_array().map_or(0, |a| a.len() as i64),
            total: totals.get(&(team, player)).copied(),
            status: status.get(&(team, player)).and_then(|v| v.as_i64()),
            last_activity: activity.get(&(team, player)).and_then(|v| v.as_str()).map(str::to_owned),
        })
        .collect();
    players.sort_by_key(|p| (p.team, p.player));
    Ok(WebTracker { tracker_url: format!("{base}/tracker/{tracker}"), players })
}

#[tauri::command]
pub async fn web_tracker(state: State<'_, AppState>, url: String) -> Result<WebTracker, CommandError> {
    let cache = state.web.clone();
    tauri::async_runtime::spawn_blocking(move || fetch(&cache, &url))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(CommandError::msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_room_and_tracker_addresses() {
        assert_eq!(
            parse("https://archipelago.gg/room/AbC-12_x").unwrap(),
            ("https://archipelago.gg".into(), "room", "AbC-12_x".into())
        );
        assert_eq!(
            parse(" http://localhost:8080/tracker/Zz9/ ").unwrap(),
            ("http://localhost:8080".into(), "tracker", "Zz9".into())
        );
        assert_eq!(parse("https://archipelago.gg/room/abc?x=1").unwrap().2, "abc");
        assert!(parse("archipelago.gg/room/abc").is_err());
        assert!(parse("https://archipelago.gg/").is_err());
        assert!(parse("ftp://archipelago.gg/room/abc").is_err());
    }

    #[test]
    fn reads_tracker_lists() {
        let v = serde_json::json!({"player_status": [{"team": 0, "player": 2, "status": 30}]});
        assert_eq!(by_player(&v, "player_status", "status")[&(0, 2)], 30);
        assert!(by_player(&v, "missing", "x").is_empty());
    }
}
