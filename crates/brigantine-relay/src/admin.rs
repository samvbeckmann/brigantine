//! The admin page and the routes behind it.
//!
//! One password guards everything. Until it is chosen, the relay prints a
//! setup link that works once. A sign-in is a cookie no script can read;
//! requests that change something also need a header that other sites'
//! pages cannot send.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use crate::api::{Api, ApiError, hash, new_token};
use crate::control::Control;
use crate::discord;
use crate::logic::Logic;
use crate::settings::{Link, Live, ROOM, RoomSettings, Settings};
use crate::source::Source;
use crate::store::{Player, Store};
use crate::worker::{Status, now_ms};

const PASSWORD: &str = "admin_password";
const SETUP: &str = "admin_setup";
const MIN_PASSWORD: usize = 10;
const DAY: i64 = 24 * 60 * 60 * 1000;
const SESSION_DAYS: i64 = 30;
const COOKIE: &str = "relay_session";
/// Every wrong password takes this long, a few at a time at most.
const WRONG: Duration = Duration::from_secs(1);
const MAX_UPLOAD: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Setup {
    hash: String,
    expires: i64,
}

#[derive(Clone)]
pub struct Admin {
    pub api: Api,
    pub control: Control,
    pub live: Live,
    pub logic: Logic,
    pub online: watch::Receiver<HashSet<Player>>,
    pub public_url: String,
    /// The password from the environment, which then is the only one.
    pub env_password: Option<Arc<str>>,
    pub tries: Arc<Semaphore>,
}

type Reply = Result<Json<Value>, ApiError>;

fn done() -> Reply {
    Ok(Json(json!({})))
}

fn bad(e: impl Into<String>) -> ApiError {
    ApiError::Bad(e.into())
}

/// Makes a link that sets the admin password, for the relay's console.
pub fn setup_link(store: &Store, public_url: &str) -> Result<String, String> {
    let token = new_token()?;
    store.set(SETUP, &Setup { hash: hash(&token), expires: now_ms() + DAY }).map_err(|e| e.to_string())?;
    Ok(format!("{}/admin#setup={token}", public_url.trim_end_matches('/')))
}

pub fn has_password(store: &Store) -> rusqlite::Result<bool> {
    Ok(store.get::<String>(PASSWORD)?.is_some())
}

fn hash_password(password: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
    let salt = SaltString::encode_b64(&salt).map_err(|e| e.to_string())?;
    Argon2::default().hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

fn matches_hash(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// A file name that stays in its folder.
fn safe_name(name: &str, endings: &[&str]) -> bool {
    let stem = endings.iter().find_map(|e| name.strip_suffix(e));
    stem.is_some_and(|s| !s.is_empty() && s.len() <= 100 && !s.starts_with([' ', '.']))
        && name.chars().all(|c| c.is_alphanumeric() || " ._-()'".contains(c))
}

/// The files the admin page can manage in the Archipelago install.
#[derive(Clone, Copy)]
enum Kind {
    Yamls,
    Apworlds,
}

impl Kind {
    fn parse(s: &str) -> Result<Self, ApiError> {
        match s {
            "yamls" => Ok(Self::Yamls),
            "apworlds" => Ok(Self::Apworlds),
            _ => Err(ApiError::Missing),
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Yamls => "Players",
            Self::Apworlds => "custom_worlds",
        }
    }

    fn endings(self) -> &'static [&'static str] {
        match self {
            Self::Yamls => &[".yaml", ".yml"],
            Self::Apworlds => &[".apworld"],
        }
    }

    /// Checks an upload is what it says.
    fn check(self, bytes: &[u8]) -> Result<(), &'static str> {
        match self {
            Self::Yamls if bytes.len() > 4 * 1024 * 1024 || std::str::from_utf8(bytes).is_err() => Err("that is not a YAML file"),
            Self::Apworlds if zip::ZipArchive::new(std::io::Cursor::new(bytes)).is_err() => Err("that is not an apworld"),
            _ => Ok(()),
        }
    }
}

/// The version in an apworld's archipelago.json, if it gives one.
fn world_version(path: &std::path::Path) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let name = z.file_names().find(|n| n.ends_with("/archipelago.json") && n.matches('/').count() == 1)?.to_owned();
    let mut text = String::new();
    z.by_name(&name).ok()?.take(64 * 1024).read_to_string(&mut text).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    Some(v["world_version"].as_str()?.to_owned())
}

impl Admin {
    pub fn router(self) -> Router {
        let api = self.api.clone();
        let page = |body: &'static [u8], mime: &'static str| {
            get(move || async move {
                let csp = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'";
                (
                    [
                        (header::CONTENT_TYPE, mime),
                        (header::CONTENT_SECURITY_POLICY, csp),
                        (header::REFERRER_POLICY, "no-referrer"),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    body,
                )
            })
        };
        let signed_in = Router::new()
            .route("/state", get(state))
            .route("/rooms", get(rooms))
            .route("/rooms/{id}", delete(delete_room))
            .route("/rooms/{id}/link", post(new_link))
            .route("/activity", get(activity))
            .route("/lookup", post(lookup))
            .route("/room", put(set_room))
            .route("/room/{action}", post(room_action))
            .route("/logic/restart", post(restart_logic))
            .route("/settings", put(set_settings))
            .route("/players", put(set_player))
            .route("/people", put(set_person))
            .route("/people/{id}", delete(remove_person))
            .route("/discord/test", post(test_discord))
            .route("/password", put(change_password))
            .route("/files/{kind}", get(files))
            .route("/files/{kind}/{name}", put(put_file).layer(DefaultBodyLimit::max(MAX_UPLOAD)).delete(delete_file))
            .route_layer(middleware::from_fn_with_state(self.clone(), require_session));
        let open = Router::new()
            .route("/session", get(session))
            .route("/login", post(login))
            .route("/setup", post(setup))
            .route("/logout", post(logout));
        let routes = open.merge(signed_in).layer(middleware::from_fn(own_page_only)).with_state(self);
        api.router()
            .nest("/v1/admin", routes)
            .route("/admin", page(include_bytes!(concat!(env!("OUT_DIR"), "/index.html")), "text/html; charset=utf-8"))
            .route("/admin/admin.js", page(include_bytes!(concat!(env!("OUT_DIR"), "/admin.js")), "text/javascript"))
            .route("/admin/admin.css", page(include_bytes!(concat!(env!("OUT_DIR"), "/admin.css")), "text/css"))
            // What a room link opens: the page for players without the app. The
            // bare address too, since the page remembers the link.
            .route("/", page(include_bytes!(concat!(env!("OUT_DIR"), "/room/index.html")), "text/html; charset=utf-8"))
            .route("/r/{room}", page(include_bytes!(concat!(env!("OUT_DIR"), "/room/index.html")), "text/html; charset=utf-8"))
            .route("/room/room.js", page(include_bytes!(concat!(env!("OUT_DIR"), "/room/room.js")), "text/javascript"))
            .route("/room/room.css", page(include_bytes!(concat!(env!("OUT_DIR"), "/room/room.css")), "text/css"))
            .route("/fonts/{file}", get(font))
    }

    async fn is_password(&self, given: String) -> Result<bool, ApiError> {
        // More guesses at once than this are turned away.
        let _turn = self.tries.try_acquire().map_err(|_| ApiError::Busy)?;
        let right = match &self.env_password {
            Some(p) => hash(p) == hash(&given),
            None => {
                let Some(stored) = self.api.read(|i| i.store.get::<String>(PASSWORD)).await? else { return Ok(false) };
                blocking(move || matches_hash(&given, &stored)).await?
            }
        };
        if !right {
            log::warn!("admin: wrong password");
            tokio::time::sleep(WRONG).await;
        }
        Ok(right)
    }

    async fn sign_in(&self) -> Result<Response, ApiError> {
        let token = new_token().map_err(ApiError::Database)?;
        let hash = hash(&token);
        self.api.read(move |i| i.store.add_session(&hash, now_ms() + SESSION_DAYS * DAY, now_ms())).await?;
        Ok(self.cookie(&token, SESSION_DAYS * DAY / 1000))
    }

    fn cookie(&self, token: &str, max_age: i64) -> Response {
        let secure = if self.public_url.starts_with("https://") { "; Secure" } else { "" };
        let c = format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/v1/admin; Max-Age={max_age}{secure}");
        ([(header::SET_COOKIE, c)], Json(json!({}))).into_response()
    }

    async fn signed_in(&self, headers: &HeaderMap) -> Result<bool, ApiError> {
        let Some(hash) = session_hash(headers) else { return Ok(false) };
        self.api.read(move |i| i.store.has_session(&hash, now_ms())).await
    }

    async fn change(&self, f: impl FnOnce(&mut Settings) + Send + 'static) -> Result<(), ApiError> {
        let live = self.live.clone();
        self.api.read(move |i| live.change(&i.store, f)).await
    }

    async fn target(&self) -> Result<Option<RoomSettings>, ApiError> {
        Ok(self.api.read(|i| i.store.get::<Option<RoomSettings>>(ROOM)).await?.flatten())
    }

    async fn set_target(&self, room: Option<RoomSettings>) -> Result<(), ApiError> {
        self.api.read(move |i| i.store.set(ROOM, &room)).await?;
        self.control.restart();
        Ok(())
    }

    /// The link players paste into Brigantine.
    fn link(&self, room: i64, token: &str) -> String {
        format!("{}/r/{room}#{token}", self.public_url.trim_end_matches('/'))
    }

    fn folder(&self, kind: Kind) -> Result<PathBuf, ApiError> {
        let dir = self.logic.install_dir().ok_or_else(|| bad("The relay has no Archipelago install."))?;
        Ok(dir.join(kind.folder()))
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(|e| ApiError::Database(e.to_string()))
}

fn session_hash(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    let token = cookies.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))?;
    Some(hash(token))
}

/// A page elsewhere can make a browser send requests here, but not with a
/// header of its own.
async fn own_page_only(req: Request, next: Next) -> Response {
    if req.method() != Method::GET && req.headers().get("x-brigantine") != Some(&HeaderValue::from_static("admin")) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut r = next.run(req).await;
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn require_session(State(a): State<Admin>, req: Request, next: Next) -> Response {
    match a.signed_in(req.headers()).await {
        Ok(true) => next.run(req).await,
        Ok(false) => (StatusCode::UNAUTHORIZED, Json(json!({"error": "Sign in first."}))).into_response(),
        Err(e) => e.into_response(),
    }
}

// Signing in

async fn session(State(a): State<Admin>, headers: HeaderMap) -> Reply {
    let has = a.env_password.is_some() || a.api.read(|i| has_password(&i.store)).await?;
    Ok(Json(json!({"signed_in": a.signed_in(&headers).await?, "has_password": has})))
}

#[derive(Deserialize)]
struct Login {
    password: String,
}

async fn login(State(a): State<Admin>, Json(l): Json<Login>) -> Result<Response, ApiError> {
    if !a.is_password(l.password).await? {
        return Err(bad("That is not the password."));
    }
    a.sign_in().await
}

#[derive(Deserialize)]
struct SetupForm {
    token: String,
    password: String,
}

async fn setup(State(a): State<Admin>, Json(s): Json<SetupForm>) -> Result<Response, ApiError> {
    if a.env_password.is_some() {
        return Err(bad("The password is set in the relay's environment."));
    }
    let password = new_password(s.password).await?;
    let given = hash(&s.token);
    let ok = a
        .api
        .read(move |i| {
            if !i.store.get::<Setup>(SETUP)?.is_some_and(|s| s.hash == given && s.expires > now_ms()) {
                return Ok(false);
            }
            i.store.set(SETUP, &Value::Null)?;
            i.store.set(PASSWORD, &password)?;
            i.store.end_sessions(None)?;
            Ok(true)
        })
        .await?;
    if !ok {
        return Err(bad("This setup link was already used or has expired. Make a new one on the relay's machine: brigantine-relay CONFIG admin"));
    }
    log::info!("admin: password set");
    a.sign_in().await
}

/// The hash of a password someone chose, if it will do.
async fn new_password(p: String) -> Result<String, ApiError> {
    if p.chars().count() < MIN_PASSWORD {
        return Err(bad(format!("Use at least {MIN_PASSWORD} characters.")));
    }
    blocking(move || hash_password(&p)).await?.map_err(ApiError::Database)
}

async fn logout(State(a): State<Admin>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(hash) = session_hash(&headers) {
        a.api.read(move |i| i.store.end_sessions(Some(&hash))).await?;
    }
    Ok(a.cookie("", 0))
}

#[derive(Deserialize)]
struct NewPassword {
    current: String,
    new: String,
}

async fn change_password(State(a): State<Admin>, Json(p): Json<NewPassword>) -> Result<Response, ApiError> {
    if a.env_password.is_some() {
        return Err(bad("The password is set in the relay's environment. Change it there."));
    }
    if !a.is_password(p.current).await? {
        return Err(bad("The current password is not right."));
    }
    let hash = new_password(p.new).await?;
    a.api
        .read(move |i| {
            i.store.set(PASSWORD, &hash)?;
            i.store.end_sessions(None)
        })
        .await?;
    a.sign_in().await
}

// The room

async fn state(State(a): State<Admin>) -> Reply {
    let target = a.target().await?;
    let room = a.api.read(|i| i.store.active_room()).await?;
    let settings = a.live.get();
    let (mut room_json, mut players) = (Value::Null, Vec::new());
    if let Some(r) = room {
        let id = r.id;
        let (link, has_link) = a.api.read(move |i| i.store.token(id)).await?;
        room_json = json!({
            "id": id, "source": r.source, "seed": r.seed, "created": r.created, "last_seen": r.last_seen,
            "link": link.map(|t| a.link(id, &t)), "has_link": has_link,
        });
        let online = a.online.borrow().clone();
        for p in a.api.players(id).await?.iter() {
            let mut v = json!(p);
            v["online"] = json!(online.contains(&(p.team, p.slot)));
            v["discord"] = json!(settings.link(&p.name));
            v["logic_error"] = json!(a.logic.error((p.team, p.slot)));
            players.push(v);
        }
    }
    Ok(Json(json!({
        "status": *a.api.status.borrow(),
        "target": target.map(|t| json!({"address": t.address, "slot": t.slot, "has_password": !t.password.is_empty(), "paused": t.paused})),
        "room": room_json,
        "players": players,
        "logic": a.logic.status(),
        "settings": {
            // Enough to tell which webhook it is, and no more.
            "webhook": settings.webhook.as_deref().map(|w| w.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>()),
            "post_logic": settings.post_logic,
            "post_goals": settings.post_goals,
            "chat": settings.chat,
            "keep_days": settings.keep_days,
        },
        "people": settings.people.iter().map(|(id, name)| json!({"user_id": id, "name": name})).collect::<Vec<_>>(),
        "env_password": a.env_password.is_some(),
        "version": env!("CARGO_PKG_VERSION"),
        "now": now_ms(),
    })))
}

#[derive(Deserialize)]
struct RoomForm {
    address: String,
    #[serde(default)]
    slot: Option<String>,
    /// Missing keeps the one known, for the same address.
    #[serde(default)]
    password: Option<String>,
}

async fn lookup(Json(r): Json<RoomForm>) -> Reply {
    let source = Source::new(&r.address, r.slot.as_deref()).map_err(bad)?;
    Ok(Json(json!({"found": source.preview().await.map_err(bad)?})))
}

async fn set_room(State(a): State<Admin>, Json(r): Json<RoomForm>) -> Reply {
    let source = Source::new(&r.address, r.slot.as_deref()).map_err(bad)?;
    let kept = a.target().await?.filter(|t| Source::new(&t.address, t.slot.as_deref()).is_ok_and(|s| s.key() == source.key()));
    let password = r.password.or(kept.map(|t| t.password)).unwrap_or_default();
    let slot = r.slot.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    a.set_target(Some(RoomSettings { address: r.address.trim().to_owned(), slot, password, paused: false })).await?;
    done()
}

async fn room_action(State(a): State<Admin>, Path(action): Path<String>) -> Reply {
    let mut target = a.target().await?.ok_or_else(|| bad("The relay is not following a room."))?;
    match action.as_str() {
        "pause" | "resume" => {
            target.paused = action == "pause";
            a.set_target(Some(target)).await?;
        }
        "reconnect" => a.control.restart(),
        "archive" => {
            a.set_target(None).await?;
            let mut status = a.api.status.clone();
            let idle = tokio::time::timeout(Duration::from_secs(15), status.wait_for(|s| *s == Status::Idle)).await.is_ok();
            if !idle {
                return Err(bad("The relay is still leaving the room; look again in a moment."));
            }
        }
        _ => return Err(ApiError::Missing),
    }
    done()
}

async fn rooms(State(a): State<Admin>) -> Reply {
    let list = a.api.read(|i| i.store.archived_rooms()).await?;
    let mut out = Vec::new();
    for r in list {
        let id = r.id;
        let players = a.api.read(move |i| i.store.stats(id)).await?;
        let (link, has_link) = a.api.read(move |i| i.store.token(id)).await?;
        let mut v = json!(r);
        v["link"] = json!(link.map(|t| a.link(id, &t)));
        v["has_link"] = json!(has_link);
        v["players"] = json!(players);
        out.push(v);
    }
    Ok(Json(json!({"rooms": out})))
}

async fn delete_room(State(a): State<Admin>, Path(id): Path<i64>) -> Reply {
    if !a.api.read(move |i| i.store.delete_room(id)).await? {
        return Err(bad("Only an archived room can be deleted."));
    }
    log::info!("admin: deleted room {id} and its history");
    done()
}

async fn new_link(State(a): State<Admin>, Path(id): Path<i64>) -> Reply {
    let token = new_token().map_err(ApiError::Database)?;
    let (h, t) = (hash(&token), token.clone());
    if !a.api.read(move |i| i.store.set_token(id, &h, &t)).await? {
        return Err(ApiError::Missing);
    }
    Ok(Json(json!({"link": a.link(id, &token)})))
}

async fn activity(State(a): State<Admin>) -> Reply {
    let events = a
        .api
        .read(|i| match i.store.active_room()? {
            Some(r) => i.store.recent(r.id, 200),
            None => Ok(Vec::new()),
        })
        .await?;
    Ok(Json(json!({"events": events, "log": crate::logs::recent()})))
}

// Settings

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsForm {
    /// Empty takes the webhook away.
    webhook: Option<String>,
    post_logic: Option<bool>,
    post_goals: Option<bool>,
    chat: Option<bool>,
    keep_days: Option<u32>,
}

async fn set_settings(State(a): State<Admin>, Json(f): Json<SettingsForm>) -> Reply {
    let webhook = f.webhook.map(|w| w.trim().to_owned());
    if let Some(w) = webhook.as_deref().filter(|w| !w.is_empty()) {
        discord::check_webhook(w).map_err(bad)?;
    }
    a.change(move |s| {
        if let Some(w) = webhook {
            s.webhook = Some(w).filter(|w| !w.is_empty());
        }
        s.post_logic = f.post_logic.unwrap_or(s.post_logic);
        s.post_goals = f.post_goals.unwrap_or(s.post_goals);
        s.chat = f.chat.unwrap_or(s.chat);
        s.keep_days = f.keep_days.unwrap_or(s.keep_days);
    })
    .await?;
    done()
}

#[derive(Deserialize)]
struct PlayerForm {
    name: String,
    /// One of the saved people; empty for nobody.
    user_id: String,
    tag: bool,
}

async fn set_player(State(a): State<Admin>, Json(p): Json<PlayerForm>) -> Reply {
    let link = (!p.user_id.is_empty()).then(|| Link { user_id: p.user_id, label: String::new(), tag: p.tag });
    if link.as_ref().is_some_and(|l| !a.live.get().people.contains_key(&l.user_id)) {
        return Err(bad("Add that person first."));
    }
    a.change(move |s| s.set_link(&p.name, link)).await?;
    done()
}

#[derive(Deserialize)]
struct PersonForm {
    user_id: String,
    name: String,
}

/// Saves someone, or renames them.
async fn set_person(State(a): State<Admin>, Json(p): Json<PersonForm>) -> Reply {
    let (id, name) = (p.user_id.trim().to_owned(), p.name.trim().to_owned());
    discord::check_user_id(&id).map_err(bad)?;
    if name.is_empty() {
        return Err(bad("Give them a name."));
    }
    a.change(move |s| {
        s.people.insert(id, name);
    })
    .await?;
    done()
}

async fn remove_person(State(a): State<Admin>, Path(id): Path<String>) -> Reply {
    a.change(move |s| s.remove_person(&id)).await?;
    done()
}

async fn test_discord(State(a): State<Admin>) -> Reply {
    let webhook = a.live.get().webhook.ok_or_else(|| bad("Save a webhook first."))?;
    discord::test(&webhook, &a.public_url).await.map_err(bad)?;
    done()
}

// Logic

async fn restart_logic(State(a): State<Admin>) -> Reply {
    a.logic.restart();
    done()
}

async fn files(State(a): State<Admin>, Path(kind): Path<String>) -> Reply {
    let kind = Kind::parse(&kind)?;
    let dir = a.folder(kind)?;
    let folder = dir.display().to_string();
    let mut list = blocking(move || {
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // The relay looks after its own bridge.
            if !e.path().is_file() || !kind.endings().iter().any(|x| name.ends_with(x)) || name == brigantine_ut::install::APWORLD_NAME {
                continue;
            }
            let version = matches!(kind, Kind::Apworlds).then(|| world_version(&e.path())).flatten();
            out.push((name, e.metadata().map_or(0, |m| m.len()), version));
        }
        out
    })
    .await?;
    list.sort();
    let list: Vec<_> = list.into_iter().map(|(name, size, version)| json!({"name": name, "size": size, "version": version})).collect();
    Ok(Json(json!({"folder": folder, "files": list})))
}

fn file_path(a: &Admin, kind: Kind, name: &str) -> Result<PathBuf, ApiError> {
    if !safe_name(name, kind.endings()) || name == brigantine_ut::install::APWORLD_NAME {
        return Err(bad(format!("The file name must end in {} and hold only letters, digits, spaces and . _ - ( ) '", kind.endings()[0])));
    }
    Ok(a.folder(kind)?.join(name))
}

async fn put_file(State(a): State<Admin>, Path((kind, name)): Path<(String, String)>, body: Bytes) -> Reply {
    let kind = Kind::parse(&kind)?;
    let path = file_path(&a, kind, &name)?;
    blocking(move || {
        kind.check(&body)?;
        // Whole or not at all.
        let tmp = path.with_extension("upload");
        std::fs::create_dir_all(path.parent().unwrap_or(&path))
            .and_then(|()| std::fs::write(&tmp, &body))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| {
                log::error!("admin: {}: {e}", path.display());
                let _ = std::fs::remove_file(&tmp);
                "the file could not be saved; see the relay's log"
            })
    })
    .await?
    .map_err(bad)?;
    log::info!("admin: uploaded {name}");
    a.logic.restart();
    done()
}

async fn delete_file(State(a): State<Admin>, Path((kind, name)): Path<(String, String)>) -> Reply {
    let kind = Kind::parse(&kind)?;
    let path = file_path(&a, kind, &name)?;
    blocking(move || std::fs::remove_file(&path)).await?.map_err(|_| bad("That file could not be removed."))?;
    log::info!("admin: removed {name}");
    a.logic.restart();
    done()
}

/// The app's fonts, for the admin page.
async fn font(Path(file): Path<String>) -> Response {
    macro_rules! fonts {
        ($($name:literal),*) => {
            match file.as_str() {
                $($name => &include_bytes!(concat!("../../../static/fonts/", $name))[..],)*
                _ => return StatusCode::NOT_FOUND.into_response(),
            }
        };
    }
    let bytes = fonts!("figtree-latin.woff2", "figtree-latin-ext.woff2", "libre-baskerville-latin.woff2", "libre-baskerville-latin-ext.woff2");
    ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "max-age=604800")], bytes).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_verify() {
        let h = hash_password("correct horse").unwrap();
        assert!(matches_hash("correct horse", &h));
        assert!(!matches_hash("wrong horse", &h));
        assert!(!matches_hash("x", "not a hash"));
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        let y = &[".yaml", ".yml"][..];
        assert!(safe_name("Mal (1).yaml", y));
        for bad in ["../a.yaml", "a/b.yaml", "a\\b.yaml", "C:a.yaml", ".yaml", ".hidden.yaml", "a.exe", "a.yaml\0"] {
            assert!(!safe_name(bad, y), "{bad}");
        }
    }

    #[test]
    fn reads_the_session_cookie() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_static("a=1; relay_session=tok; b=2"));
        assert_eq!(session_hash(&h), Some(hash("tok")));
        h.insert(header::COOKIE, HeaderValue::from_static("relay_sessionx=tok"));
        assert_eq!(session_hash(&h), None);
    }
}
