//! Follows the room: finds it, logs in to every slot, records, and comes
//! back whenever the connection is lost.
//!
//! One slot logs in first. That tells which seed this is and who else is
//! in the room; the rest then log in one after another. While at least one
//! slot is connected the room counts as up, and slots that drop reconnect
//! on their own. When none is left, everything is dropped and the room is
//! looked up again, since a web host may have moved it to another port.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use brigantine_ap::connection::{self, ConnHandle, ConnStatus, OTHER_ROOM, REFUSED};
use brigantine_ap::protocol::{ClientMessage, DEATH_LINK};
use brigantine_ap::{ConnEvent, ConnectParams, DataPackageCache, Session, SlotId, TrackerEvent, UiEvent};
use serde::Serialize;
use serde_json::json;
use tokio::sync::{mpsc, watch};

use crate::discord::{Notice, Notices};
use crate::logic::Logic;
use crate::recorder::{Recorder, TAG, death_of, is_own_noise};
use crate::settings::Live;
use crate::source::{LookupError, Source, Target};
use crate::store::{Player, Store};

const FIRST_RETRY: Duration = Duration::from_secs(5);
const MAX_RETRY: Duration = Duration::from_secs(60);
/// Between logins, to spare the server and the room's chat.
const LOGIN_GAP: Duration = Duration::from_millis(300);
/// How stale `last_seen` can be after a crash.
const HEARTBEAT: Duration = Duration::from_secs(15);
/// A login's state (items, goals) arrives right after it; what comes in
/// this time is taken as having happened before.
const SETTLE: Duration = Duration::from_secs(3);

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Whether the relay is in the room, for the apps.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    /// No room to follow.
    Idle,
    Paused,
    /// Only a change of settings can help.
    Failed { error: String },
    Connecting,
    Following,
    Sleeping,
    Reconnecting { error: String },
}

pub struct Worker {
    pub status: watch::Sender<Status>,
    /// Who the relay is logged in as right now.
    pub online: watch::Sender<HashSet<Player>>,
    pub live: Live,
    pub store: Store,
    pub source: Source,
    pub password: String,
    pub cache: Arc<DataPackageCache>,
    pub stop: watch::Receiver<bool>,
    pub logic: Logic,
    pub notices: Notices,
    /// Lines to say in the room's chat, as the player.
    pub chat: mpsc::UnboundedReceiver<(Player, String)>,
}

/// How a visit to the room ended.
enum End {
    Stopped,
    /// Was up; the last connection went away.
    Lost,
    /// Never got in.
    Failed(String),
    /// Trying again won't help.
    Refused(String),
}

impl Worker {
    /// Runs until stopped, or until something only the user can fix.
    pub async fn run(&mut self) -> Result<(), String> {
        let mut retry = FIRST_RETRY;
        let mut last_note = String::new();
        loop {
            let mut wait = retry;
            let mut asleep = false;
            let found = tokio::select! {
                r = self.source.locate() => r,
                _ = self.stop.wait_for(|s| *s) => return Ok(()),
            };
            let note = match found {
                Ok(Target::At { server, slot }) => {
                    log::debug!("connecting to {server} as {slot}");
                    let end = self.visit(server, slot).await;
                    self.online.send_replace(HashSet::new());
                    match end.map_err(|e| format!("history database: {e}"))? {
                        End::Stopped => return Ok(()),
                        End::Refused(e) => return Err(e),
                        End::Lost => {
                            retry = FIRST_RETRY;
                            wait = FIRST_RETRY;
                            "lost the room; looking for it again".to_owned()
                        }
                        End::Failed(e) => {
                            retry = (retry * 2).min(MAX_RETRY);
                            format!("could not connect, still trying: {e}")
                        }
                    }
                }
                Ok(Target::Sleeping) => {
                    wait = MAX_RETRY;
                    asleep = true;
                    "the room is asleep; waiting for a player to open its page".to_owned()
                }
                Err(LookupError::Fatal(e)) => return Err(e),
                Err(LookupError::Retry(e)) => {
                    retry = (retry * 2).min(MAX_RETRY);
                    e
                }
            };
            self.status.send_replace(if asleep { Status::Sleeping } else { Status::Reconnecting { error: note.clone() } });
            // Once per change, not on every attempt.
            if note != last_note {
                log::info!("{note}");
                last_note = note;
            }
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.stop.wait_for(|s| *s) => return Ok(()),
            }
        }
    }

    async fn visit(&mut self, server: String, first: String) -> rusqlite::Result<End> {
        let (tx, mut rx) = mpsc::unbounded_channel::<(SlotId, ConnEvent)>();
        // A server address may host a new game; a room page may not.
        let mut seed = if self.source.is_page() { self.store.seed_of(&self.source.key())? } else { None };
        let mut session = Session::new(self.cache.clone());
        let mut conns: HashMap<SlotId, ConnHandle> = HashMap::new();
        let mut next_id: SlotId = 1;
        let mut login = |session: &mut Session, conns: &mut HashMap<SlotId, ConnHandle>, name: &str, seed: Option<String>| {
            let (id, tx, scout) = (next_id, tx.clone(), next_id == 1);
            next_id += 1;
            session.add_slot(id, name, false);
            let params = ConnectParams {
                server: server.clone(),
                slot: name.to_owned(),
                password: self.password.clone(),
                uuid: "brigantine-relay".into(),
                tags: vec!["Tracker".into(), TAG.into(), DEATH_LINK.into()],
                expected_seed: seed,
            };
            let sink: connection::EventSink = Arc::new(move |e| {
                let _ = tx.send((id, e));
            });
            // The first login gets one try, so this loop can look the room
            // up again; the others keep retrying by themselves.
            conns.insert(id, connection::spawn(params, self.cache.clone(), sink, !scout));
        };
        login(&mut session, &mut conns, &first, seed.clone());
        // Nothing said for an earlier visit is news now.
        while self.chat.try_recv().is_ok() {}

        let mut up: Option<(i64, Recorder)> = None;
        let mut connected: HashSet<SlotId> = HashSet::new();
        let mut since: HashMap<SlotId, Instant> = HashMap::new();
        let mut waiting: VecDeque<String> = VecDeque::new();
        let mut logins = tokio::time::interval(LOGIN_GAP);
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        loop {
            let (id, event) = tokio::select! {
                Some(e) = rx.recv() => e,
                _ = logins.tick(), if !waiting.is_empty() => {
                    if let Some(name) = waiting.pop_front() {
                        login(&mut session, &mut conns, &name, seed.clone());
                    }
                    continue;
                }
                Some((player, text)) = self.chat.recv() => {
                    if !self.live.get().chat {
                        continue;
                    }
                    let id = connected.iter().find(|id| {
                        session.slot_view(**id).and_then(|s| s.team.zip(s.slot)) == Some(player)
                    });
                    if let Some(c) = id.and_then(|id| conns.get(id)) {
                        c.send(ClientMessage::Say { text });
                    }
                    continue;
                }
                _ = heartbeat.tick(), if up.is_some() => {
                    if let Some((room, _)) = &up {
                        self.store.seen(*room, now_ms())?;
                    }
                    continue;
                }
                _ = self.stop.wait_for(|s| *s) => {
                    if let Some((room, _)) = &up {
                        self.store.seen(*room, now_ms())?;
                    }
                    return Ok(End::Stopped);
                }
            };
            if is_own_noise(&event) {
                continue;
            }
            let now = now_ms();
            match &event {
                ConnEvent::Room(info) => seed = Some(info.seed_name.clone()),
                ConnEvent::Connected(_) => {
                    connected.insert(id);
                    since.insert(id, Instant::now());
                }
                ConnEvent::Status(ConnStatus::Disconnected { error }) => {
                    connected.remove(&id);
                    let error = error.clone().unwrap_or_default();
                    if up.is_none() {
                        return Ok(if error.starts_with(REFUSED) { End::Refused(error) } else { End::Failed(error) });
                    }
                    if error != OTHER_ROOM {
                        log::warn!("not following {}: {error}", session.slot_view(id).map(|s| s.name).unwrap_or_default());
                    }
                }
                ConnEvent::Status(ConnStatus::Reconnecting { .. }) => {
                    connected.remove(&id);
                }
                _ => {}
            }
            let login_event = matches!(event, ConnEvent::Connected(_));
            // After the login itself: only then can the slot be read.
            let moved = matches!(event, ConnEvent::Connected(_) | ConnEvent::Status(_));
            let ready = matches!(event, ConnEvent::Status(ConnStatus::Connected));
            let death = death_of(&event);
            let applied = session.apply(id, event);
            for (slot, msg) in applied.outgoing {
                if let Some(c) = conns.get(&slot) {
                    c.send(msg);
                }
            }

            if moved {
                let online = connected.iter().filter_map(|id| session.slot_view(*id).and_then(|s| s.team.zip(s.slot))).collect();
                self.online.send_if_modified(|o| *o != online && { *o = online; true });
            }

            if login_event {
                if up.is_none() {
                    let room = self.store.open_room(&self.source.key(), seed.as_deref().unwrap_or(""), now)?;
                    if let Some(end) = room.last_seen {
                        self.store.add_event(room.id, now, "gap", None, &json!({"start": end, "end": now}))?;
                    }
                    self.store.seen(room.id, now)?;
                    let others = session.other_players();
                    log::info!("following the room: {} players", others.len() + 1);
                    let view = session.room_view();
                    for (team, slot, name) in &others {
                        let game = view.as_ref().and_then(|v| v.players.iter().find(|p| (p.team, p.slot) == (*team, *slot)));
                        self.store.put_slot(room.id, (*team, *slot), name, game.map_or("", |p| &p.game), None)?;
                    }
                    waiting.extend(others.into_iter().map(|(_, _, name)| name));
                    self.status.send_replace(Status::Following);
                    self.logic.set_room(room.id);
                    let recorder = Recorder::new(&self.store, room.id, room.last_seen.is_some())?;
                    self.logic.set_hinted(recorder.hinted());
                    up = Some((room.id, recorder));
                }
                if let (Some((room, _)), Some(s)) = (&up, session.slot_view(id))
                    && let Some(player) = s.team.zip(s.slot)
                {
                    self.store.put_slot(*room, player, &s.name, s.game.as_deref().unwrap_or(""), Some(s.total as i64))?;
                    log::info!("logged in to {} ({}/{} checks)", s.name, s.checked, s.total);
                }
            }
            if let Some((room, recorder)) = &mut up {
                let late = since.get(&id).is_some_and(|t| t.elapsed() < SETTLE);
                let news = recorder.record(&self.store, &session, id, death.as_ref(), &applied.ui, &applied.tracker, late, now)?;
                let changed = ready || applied.ui.iter().any(|e| matches!(e, UiEvent::Hints { .. })) || applied.tracker.iter().any(|e| {
                    matches!(e, TrackerEvent::Connected { .. } | TrackerEvent::Items { .. } | TrackerEvent::Locations { .. })
                });
                if changed && let Some(input) = session.ut_input(id) {
                    self.logic.update(input, news.picked_up);
                }
                if news.hints {
                    self.logic.set_hinted(recorder.hinted());
                }
                for p in &news.goals {
                    if let Some((name, game)) = self.store.slot(*room, *p)? {
                        self.notices.send(Notice::Goal { name, game });
                    }
                }
                if !news.goals.is_empty() && self.store.all_done(*room)? {
                    self.notices.send(Notice::Finished);
                }
                if connected.is_empty() {
                    self.store.seen(*room, now)?;
                    return Ok(End::Lost);
                }
            }
        }
    }
}
