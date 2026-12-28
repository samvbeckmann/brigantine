//! Multiworld progress from an Archipelago web host's tracker API, for the
//! overview panel. The user pastes the room's address; we read
//! `/api/room_status/<room>` for the tracker id, then `/api/tracker/<id>`
//! (checks done, client status, activity, every player's hints) and, once
//! per tracker,
//! `/api/static_tracker/<id>` (location totals).

use std::collections::{HashMap, HashSet};

use brigantine_ap::protocol::Hint;
use brigantine_ap::session::HintView;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::AppState;
use crate::commands::CommandError;

/// (team, player) → total locations.
type Totals = HashMap<(i64, i64), i64>;

#[derive(Default)]
pub struct WebTrackerCache {
    /// By tracker id.
    totals: Mutex<HashMap<String, Totals>>,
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
    /// Every player's hints, named with the connected room's data.
    hints: Vec<HintView>,
}

/// A hint as the web host sends it: a tuple (receiving_player,
/// finding_player, location, item, found, entrance, item_flags, status),
/// the last three missing on older hosts. An object is accepted too.
fn parse_hint(v: &Value) -> Option<Hint> {
    if v.is_object() {
        return serde_json::from_value(v.clone()).ok();
    }
    let a = v.as_array()?;
    Some(Hint {
        receiving_player: a.first()?.as_i64()?,
        finding_player: a.get(1)?.as_i64()?,
        location: a.get(2)?.as_i64()?,
        item: a.get(3)?.as_i64()?,
        found: a.get(4)?.as_bool()?,
        entrance: a.get(5).and_then(Value::as_str).unwrap_or_default().to_owned(),
        item_flags: a.get(6).and_then(Value::as_u64).unwrap_or(0) as u32,
        status: (a.get(7).and_then(Value::as_u64).unwrap_or(0) as u8).into(),
    })
}

/// All hints in a tracker reply, each once: the host lists a hint under
/// both the finding and the receiving player.
fn hints(live: &Value) -> Vec<(i64, Hint)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (&(team, _), list) in &by_player(live, "hints", "hints") {
        for h in list.as_array().into_iter().flatten().filter_map(parse_hint) {
            if seen.insert((team, h.finding_player, h.location)) {
                out.push((team, h));
            }
        }
    }
    out.sort_by_key(|(t, h)| (*t, h.finding_player, h.location));
    out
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

/// The tracker's address, its players, and raw hints by team.
type Fetched = (String, Vec<WebPlayer>, Vec<(i64, Hint)>);

/// The hints are named by the caller.
fn fetch(cache: &WebTrackerCache, url: &str) -> Result<Fetched, String> {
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
    Ok((format!("{base}/tracker/{tracker}"), players, hints(&live)))
}

#[tauri::command]
pub async fn web_tracker(state: State<'_, AppState>, url: String) -> Result<WebTracker, CommandError> {
    let cache = state.web.clone();
    let (tracker_url, players, raw) = tauri::async_runtime::spawn_blocking(move || fetch(&cache, &url))
        .await
        .map_err(|e| CommandError::msg(e.to_string()))?
        .map_err(CommandError::msg)?;
    let hints = state.ap.foreign_hint_views(&raw);
    Ok(WebTracker { tracker_url, players, hints })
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
    fn reads_hints_once_each() {
        let v = serde_json::json!({"hints": [
            {"team": 0, "player": 1, "hints": [[2, 1, 77, 5, false, "", 1, 30], [1, 1, 78, 6, true]]},
            {"team": 0, "player": 2, "hints": [[2, 1, 77, 5, false, "", 1, 30]]},
        ]});
        let hs = hints(&v);
        assert_eq!(hs.len(), 2);
        let h = &hs[0].1;
        assert_eq!((h.receiving_player, h.finding_player, h.location, h.item), (2, 1, 77, 5));
        assert_eq!((h.item_flags, u8::from(h.status)), (1, 30));
        assert!(hs[1].1.found && hs[1].1.entrance.is_empty());
    }

    #[test]
    fn reads_tracker_lists() {
        let v = serde_json::json!({"player_status": [{"team": 0, "player": 2, "status": 30}]});
        assert_eq!(by_player(&v, "player_status", "status")[&(0, 2)], 30);
        assert!(by_player(&v, "missing", "x").is_empty());
    }
}
