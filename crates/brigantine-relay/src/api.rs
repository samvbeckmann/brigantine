//! The HTTP API Brigantine reads the room from.
//!
//! Every room has a random read token, kept only as a hash. The live
//! socket takes it as the first message, since browsers cannot add headers
//! to a socket and an address may end up in logs.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use brigantine_ut::{SlotLogic, UtLocation};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, watch};

use crate::logic::{AppLogic, Logic};
use crate::store::{EventQuery, Player, PlayerStats, Room, Store};
use crate::worker::{Status, now_ms};

/// Events per message or page.
const PAGE: usize = 500;
/// How long a new socket has to send its token.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// A sign of life for the app, which cannot see protocol pings.
const HEARTBEAT: Duration = Duration::from_secs(30);
/// Bursts (a release, say) are gathered this long before being sent.
const GATHER: Duration = Duration::from_millis(250);

pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| format!("no randomness: {e}"))?;
    Ok(hex(&bytes))
}

pub fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

type Players = Arc<Vec<PlayerStats>>;

pub struct Inner {
    pub store: Store,
    /// Player stats as of (room, last event), shared by every reader.
    stats: Option<(i64, i64, Players)>,
}

#[derive(Clone)]
pub struct Api {
    /// The API's own database connection, apart from the recorder's.
    inner: Arc<Mutex<Inner>>,
    events: watch::Receiver<i64>,
    pub status: watch::Receiver<Status>,
    logic: Logic,
}

pub enum ApiError {
    Denied,
    /// Something the admin page can put right.
    Bad(String),
    Missing,
    Busy,
    Database(String),
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            // The same answer for a wrong token and an unknown room.
            Self::Denied => (StatusCode::UNAUTHORIZED, Json(json!({"error": DENIED}))).into_response(),
            Self::Bad(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response(),
            Self::Missing => (StatusCode::NOT_FOUND, Json(json!({"error": "There is no such thing here."}))).into_response(),
            Self::Busy => (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "Too many tries. Wait a moment."}))).into_response(),
            Self::Database(e) => {
                log::error!("API: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "the relay's database failed"}))).into_response()
            }
        }
    }
}

const DENIED: &str = "this room link is not valid (any more)";

#[derive(Deserialize)]
struct EventParams {
    #[serde(default)]
    since: i64,
    /// Comma-separated.
    #[serde(default)]
    kinds: String,
    limit: Option<usize>,
}

/// What an app sends on a live socket after the first message.
#[derive(Deserialize)]
#[serde(untagged)]
enum FromApp {
    /// What it worked out for a slot it plays.
    Report(AppLogic),
    /// The slots, as (team, slot), whose full logic it shows now. Replaces
    /// the earlier ones.
    Watch { watch: Vec<Player> },
    /// Why a check is or is not in logic; `id` comes back with the answer.
    Explain { explain: Explain },
    /// The color someone picked for a slot they play.
    Color { color: Picked },
}

#[derive(Deserialize)]
struct Picked {
    team: i64,
    slot: i64,
    /// "#rrggbb".
    color: String,
}

/// Every app shows it, so nothing but a plain color gets through.
fn is_color(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Deserialize)]
struct Explain {
    id: i64,
    team: i64,
    slot: i64,
    location: i64,
}

/// Most slots an app can watch, and questions it can have waiting.
const MAX_WATCHED: usize = 32;
const MAX_ASKED: usize = 8;
/// Most color changes on one connection: each is kept in the history.
const MAX_COLORS: usize = 100;

/// The slots an app shows, and what it already has of each.
#[derive(Default)]
struct Watched(HashMap<Player, Sent>);

#[derive(Default)]
struct Sent {
    /// The number of the list last sent; None inside for "there is none".
    rev: Option<Option<u64>>,
    /// Checks whose names the app has.
    named: HashSet<i64>,
}

impl Watched {
    fn set(&mut self, players: Vec<Player>) {
        let players: HashSet<_> = players.into_iter().take(MAX_WATCHED).collect();
        self.0.retain(|p, _| players.contains(p));
        for p in players {
            self.0.entry(p).or_default();
        }
    }

    /// What changed since the last call. Names go out once per check, and
    /// after that only ids: a big game's names alone are over 100 kB.
    fn news(&mut self, list: impl Fn(Player) -> Option<(u64, Arc<SlotLogic>)>) -> Vec<Value> {
        let mut out = Vec::new();
        for (&player, sent) in &mut self.0 {
            let now = list(player);
            let rev = now.as_ref().map(|(r, _)| *r);
            if sent.rev == Some(rev) {
                continue;
            }
            sent.rev = Some(rev);
            let logic = now.map(|(_, l)| logic_json(&l, &mut sent.named));
            out.push(json!({"type": "logic", "team": player.0, "slot": player.1, "logic": logic}));
        }
        out
    }
}

fn logic_json(l: &SlotLogic, named: &mut HashSet<i64>) -> Value {
    if !l.ok {
        // The reason can name folders on this machine.
        return json!({"ok": false, "needs_yaml": l.needs_yaml});
    }
    let all = || l.locations.iter().chain(&l.out_of_logic).chain(&l.checked);
    let names: Vec<_> = all().filter(|x| named.insert(x.id)).map(|x| json!([x.id, x.name, x.region])).collect();
    let ids = |f: fn(&&UtLocation) -> bool| all().filter(f).map(|x| x.id).collect::<Vec<_>>();
    let of = |v: &[UtLocation], glitched: bool| v.iter().filter(|x| x.glitched == glitched).map(|x| x.id).collect::<Vec<_>>();
    json!({
        "ok": true,
        "names": names,
        "in": of(&l.locations, false),
        "breaks": of(&l.locations, true),
        "out": l.out_of_logic.iter().map(|x| x.id).collect::<Vec<_>>(),
        "checked": l.checked.iter().map(|x| x.id).collect::<Vec<_>>(),
        "hinted": ids(|x| x.hinted),
        "excluded": ids(|x| x.excluded),
        "unconnected": l.unconnected,
        "goal": l.goal,
    })
}

/// The first message on a live socket.
#[derive(Deserialize)]
struct Hello {
    token: String,
    /// Continue after this event; without it, start from the beginning, but
    /// with only the last `tail` feed lines.
    since: Option<i64>,
    #[serde(default)]
    tail: usize,
    #[serde(default)]
    kinds: Vec<String>,
}

impl Api {
    pub fn new(store: Store, events: watch::Receiver<i64>, status: watch::Receiver<Status>, logic: Logic) -> Self {
        Self { inner: Arc::new(Mutex::new(Inner { store, stats: None })), events, status, logic }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/health", get(|| async { "ok" }))
            .route("/icon.png", get(|| async { ([(header::CONTENT_TYPE, "image/png")], ICON) }))
            .route("/v1/rooms/{room}", get(summary))
            .route("/v1/rooms/{room}/events", get(events))
            .route("/v1/rooms/{room}/live", get(live))
            .with_state(self)
    }

    /// Runs a database read off the async threads.
    pub async fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Inner) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, ApiError> {
        let inner = self.inner.clone();
        tokio::task::spawn_blocking(move || f(&mut inner.lock().unwrap_or_else(|e| e.into_inner())))
            .await
            .map_err(|e| ApiError::Database(e.to_string()))?
            .map_err(Into::into)
    }

    async fn room(&self, id: i64, token: &str) -> Result<Room, ApiError> {
        let hash = hash(token);
        self.read(move |i| i.store.room_for(id, &hash)).await?.ok_or(ApiError::Denied)
    }

    pub async fn players(&self, room: i64) -> Result<Players, ApiError> {
        self.read(move |i| {
            let last = i.store.last_event(room)?;
            if let Some((r, e, players)) = &i.stats
                && (*r, *e) == (room, last)
            {
                return Ok(players.clone());
            }
            let players = Arc::new(i.store.stats(room)?);
            i.stats = Some((room, last, players.clone()));
            Ok(players)
        })
        .await
    }

    /// The relay's state in a room; it only has one for the active room.
    fn status_of(&self, room: &Room) -> Value {
        if room.archived.is_some() { json!({"state": "archived"}) } else { json!(*self.status.borrow()) }
    }

    async fn hello(&self, room: &Room) -> Result<Value, ApiError> {
        let players = self.players(room.id).await?;
        // `now` lets the app correct for a clock that differs from ours.
        Ok(json!({"room": room, "status": self.status_of(room), "players": *players, "now": now_ms(), "announces": true, "colors": true, "lists": self.logic.has_lists(), "opens": self.logic.has_lists()}))
    }
}

fn bearer(headers: &HeaderMap) -> &str {
    headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("")
}

async fn summary(State(api): State<Api>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let room = api.room(id, bearer(&headers)).await?;
    Ok(Json(api.hello(&room).await?))
}

async fn events(
    State(api): State<Api>,
    Path(id): Path<i64>,
    Query(p): Query<EventParams>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let room = api.room(id, bearer(&headers)).await?.id;
    let kinds = p.kinds.split(',').filter(|k| !k.is_empty()).map(str::to_owned).collect();
    let query = EventQuery { since: p.since, kinds, limit: p.limit.unwrap_or(PAGE).clamp(1, PAGE), messages_after: 0 };
    let limit = query.limit;
    let list = api.read(move |i| i.store.events(room, &query)).await?;
    Ok(Json(json!({"more": list.len() == limit, "events": list})))
}

async fn live(State(api): State<Api>, Path(id): Path<i64>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(16 * 1024).on_upgrade(move |socket| async move {
        let mut socket = socket;
        // Ends when the app goes away; nothing to report then.
        if let Err(e) = serve(&api, id, &mut socket).await
            && let Some(e) = e
        {
            let (denied, error) = match e {
                ApiError::Database(e) => {
                    log::error!("API: {e}");
                    (false, "the relay's database failed".to_owned())
                }
                _ => (true, DENIED.to_owned()),
            };
            let _ = send(&mut socket, &json!({"type": "error", "error": error, "denied": denied})).await;
        }
    })
}

/// `None` is a closed socket.
type Gone = Option<ApiError>;

async fn send(socket: &mut WebSocket, v: &Value) -> Result<(), Gone> {
    socket.send(Message::text(v.to_string())).await.map_err(|_| None)
}

async fn serve(api: &Api, id: i64, socket: &mut WebSocket) -> Result<(), Gone> {
    let first = tokio::time::timeout(HELLO_TIMEOUT, socket.recv()).await.map_err(|_| None)?;
    let Some(Ok(Message::Text(text))) = first else { return Err(None) };
    let hello: Hello = serde_json::from_str(&text).map_err(|_| Some(ApiError::Denied))?;
    let room = api.room(id, &hello.token).await?;
    let token_hash = hash(&hello.token);

    let (mut added, mut status) = (api.events.clone(), api.status.clone());
    let mut query = EventQuery { since: hello.since.unwrap_or(0), kinds: hello.kinds, limit: PAGE, messages_after: 0 };
    if hello.since.is_none() {
        query.messages_after = api.read(move |i| i.store.message_tail(room.id, hello.tail)).await?;
    }
    let mut players = api.players(room.id).await?;
    let mut greeting = api.hello(&room).await?;
    greeting["type"] = json!("hello");
    send(socket, &greeting).await?;

    let mut watched = Watched::default();
    let mut lists = api.logic.list_changes();
    let mut opened = api.logic.opens_changes();
    let mut opens = api.logic.opens(room.id);
    if api.logic.has_lists() {
        send(socket, &json!({"type": "opens", "opens": opens})).await?;
    }
    let (answers, mut answered) = mpsc::channel::<Value>(MAX_ASKED);
    let mut asked = 0;
    let mut colors = 0;

    let mut beat = tokio::time::interval(HEARTBEAT);
    beat.reset();
    loop {
        // Everything new since last time; marked seen first, so an event
        // added while reading wakes the loop again.
        added.mark_unchanged();
        loop {
            let q = query.clone();
            let list = api.read(move |i| i.store.events(room.id, &q)).await?;
            let more = list.len() == PAGE;
            if let Some(last) = list.last() {
                query.since = last.id;
                send(socket, &json!({"type": "events", "events": list, "more": more})).await?;
            }
            if !more {
                break;
            }
        }
        let now = api.players(room.id).await?;
        if now != players {
            players = now;
            send(socket, &json!({"type": "players", "players": *players})).await?;
        }
        // Wait for news, answering the app's side of the socket meanwhile.
        loop {
            tokio::select! {
                r = added.changed() => {
                    r.map_err(|_| None)?;
                    tokio::time::sleep(GATHER).await;
                    break;
                }
                r = status.changed() => {
                    r.map_err(|_| None)?;
                    send(socket, &json!({"type": "status", "status": api.status_of(&room)})).await?;
                }
                r = lists.changed() => {
                    r.map_err(|_| None)?;
                    for v in watched.news(|p| api.logic.list(room.id, p)) {
                        send(socket, &v).await?;
                    }
                }
                r = opened.changed() => {
                    r.map_err(|_| None)?;
                    let now = api.logic.opens(room.id);
                    if now != opens {
                        opens = now;
                        send(socket, &json!({"type": "opens", "opens": opens})).await?;
                    }
                }
                Some(v) = answered.recv() => {
                    asked -= 1;
                    send(socket, &v).await?;
                }
                _ = beat.tick() => {
                    // A replaced link also ends sockets opened with it.
                    let hash = token_hash.clone();
                    if api.read(move |i| i.store.room_for(room.id, &hash)).await?.is_none() {
                        return Err(Some(ApiError::Denied));
                    }
                    send(socket, &json!({"type": "status", "status": api.status_of(&room)})).await?;
                }
                m = socket.recv() => match m {
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(None),
                    Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                        Ok(FromApp::Report(report)) => api.logic.app_report(room.id, report),
                        Ok(FromApp::Watch { watch }) => {
                            watched.set(watch);
                            for v in watched.news(|p| api.logic.list(room.id, p)) {
                                send(socket, &v).await?;
                            }
                        }
                        Ok(FromApp::Explain { explain: e }) if asked < MAX_ASKED => {
                            asked += 1;
                            let (logic, answers) = (api.logic.clone(), answers.clone());
                            tokio::spawn(async move {
                                let mut v = match logic.explain(room.id, (e.team, e.slot), e.location).await {
                                    Ok(r) => json!({"result": r}),
                                    Err(e) => json!({"error": e}),
                                };
                                v["type"] = json!("explained");
                                v["id"] = json!(e.id);
                                let _ = answers.send(v).await;
                            });
                        }
                        Ok(FromApp::Explain { explain: e }) => {
                            send(socket, &json!({"type": "explained", "id": e.id, "error": "The relay is busy. Try again in a moment."})).await?;
                        }
                        Ok(FromApp::Color { color: c }) if colors < MAX_COLORS && is_color(&c.color) => {
                            colors += 1;
                            // The event it adds sends the players again.
                            api.read(move |i| i.store.set_color(room.id, (c.team, c.slot), &c.color, now_ms())).await?;
                        }
                        Ok(FromApp::Color { .. }) => {}
                        // From a newer app.
                        Err(_) => {}
                    },
                    Some(Ok(_)) => {}
                },
            }
        }
    }
}

/// The picture on Discord posts.
pub const ICON: &[u8] = include_bytes!("../../../src-tauri/icons/128x128@2x.png");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_names_once() {
        let loc = |id: i64, glitched| UtLocation { id, name: format!("L{id}"), region: "R".into(), glitched, hinted: id == 2, excluded: false };
        let logic = |locations, out_of_logic, checked| Arc::new(SlotLogic { ok: true, locations, out_of_logic, checked, ..Default::default() });
        let mut w = Watched::default();
        assert!(w.news(|_| None).is_empty());
        w.set(vec![(0, 1)]);
        let first = logic(vec![loc(1, false), loc(2, true)], vec![loc(3, false)], vec![]);
        let v = &w.news(|_| Some((1, first.clone())))[0]["logic"];
        assert_eq!(v["names"].as_array().unwrap().len(), 3);
        assert_eq!((&v["in"], &v["breaks"], &v["out"], &v["hinted"]), (&json!([1]), &json!([2]), &json!([3]), &json!([2])));
        // Nothing new, also when the app repeats what it shows.
        w.set(vec![(0, 1)]);
        assert!(w.news(|_| Some((1, first.clone()))).is_empty());
        let next = logic(vec![loc(2, true), loc(3, false)], vec![], vec![loc(1, false)]);
        let v = &w.news(|_| Some((2, next.clone())))[0]["logic"];
        assert_eq!((&v["names"], &v["in"], &v["checked"]), (&json!([]), &json!([3]), &json!([1])));
        // Gone is said once.
        assert!(w.news(|_| None)[0]["logic"].is_null());
        assert!(w.news(|_| None).is_empty());
        // Shown again later, it starts over.
        w.set(vec![]);
        w.set(vec![(0, 1)]);
        assert_eq!(w.news(|_| Some((2, next.clone())))[0]["logic"]["names"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn tells_messages_apart() {
        let p = |s: &str| serde_json::from_str::<FromApp>(s);
        assert!(matches!(p(r#"{"team":0,"slot":1,"in_logic":1,"breaks":0,"out":2,"goal":null,"new":0,"items":3}"#), Ok(FromApp::Report(_))));
        assert!(matches!(p(r#"{"watch":[[0,1],[0,2]]}"#), Ok(FromApp::Watch { watch }) if watch.len() == 2));
        assert!(matches!(p(r#"{"explain":{"id":1,"team":0,"slot":1,"location":5}}"#), Ok(FromApp::Explain { .. })));
        assert!(matches!(p(r##"{"color":{"team":0,"slot":1,"color":"#338ced"}}"##), Ok(FromApp::Color { color }) if color.slot == 1));
        assert!(p(r#"{"later":1}"#).is_err());
    }

    #[test]
    fn only_plain_colors() {
        assert!(is_color("#338ced") && is_color("#338CED"));
        for bad in ["", "338ced", "#338ce", "#338cedff", "red", "#33 ced", "url(x)", "#338cé"] {
            assert!(!is_color(bad), "{bad}");
        }
    }

    #[test]
    fn tokens_are_random_and_hash_the_same() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 48);
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
