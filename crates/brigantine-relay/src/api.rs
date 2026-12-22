//! The HTTP API Brigantine reads the room from.
//!
//! Every room has a random read token, kept only as a hash. The live
//! socket takes it as the first message, since browsers cannot add headers
//! to a socket and an address may end up in logs.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::logic::{AppLogic, Logic};
use crate::store::{EventQuery, PlayerStats, Room, Store};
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
            .route("/r/{room}", get(|| async { Html(LINK_PAGE) }))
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
        Ok(json!({"room": room, "status": self.status_of(room), "players": *players, "now": now_ms(), "announces": true}))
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
                    // What the app worked out for a slot it plays.
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(report) = serde_json::from_str::<AppLogic>(&text) {
                            api.logic.app_report(room.id, report);
                        }
                    }
                    Some(Ok(_)) => {}
                },
            }
        }
    }
}

/// The picture on Discord posts.
pub const ICON: &[u8] = include_bytes!("../../../src-tauri/icons/128x128@2x.png");

/// What a room link shows when opened in a browser.
const LINK_PAGE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'>\
<title>Brigantine Relay</title><style>body{font:16px system-ui;margin:4rem auto;max-width:32rem;padding:0 1rem;\
background:#14181d;color:#d8dee6}</style><h1>Brigantine Relay</h1><p>This link connects Brigantine to a room's history. \
Copy the whole address and paste it into Brigantine, under Options, Relay.</p>";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_hash_the_same() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 48);
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
