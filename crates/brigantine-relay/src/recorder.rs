//! Turns what the session reports into recorded events.
//!
//! The server repeats a slot's whole state on every login, so each check
//! and item is compared with what is already recorded and only news is
//! written. News that a login brings happened while the relay was away and
//! is marked `late`.

use std::collections::HashMap;

use brigantine_ap::session::{HintView, MessageKind, Part, ReceivedView, RoomView};
use brigantine_ap::{ConnEvent, Session, SlotId, TrackerEvent, UiEvent, protocol::ServerMessage};
use serde_json::{Value, json};

use crate::logic::Hinted;
use crate::store::{HintKey, Known, Player, Store};

/// Tags the relay logs in with. Deaths reach every login; the session
/// reports each once.
pub const TAG: &str = "BrigantineRelay";
/// ClientStatus.CLIENT_GOAL
const GOAL: i64 = 30;

type Result<T> = rusqlite::Result<T>;

/// What a recorded event means for the rest of the relay.
#[derive(Debug, Default)]
pub struct News {
    /// The connection's own slot received items just now.
    pub picked_up: bool,
    /// Players who reached their goal.
    pub goals: Vec<Player>,
    /// Hints are new, found, or have another status.
    pub hints: bool,
}

pub struct Recorder {
    room: i64,
    /// The room was followed before, so what a login brings is news from
    /// while the relay was away, not the state it first found.
    resumed: bool,
    known: HashMap<Player, Known>,
    /// Each hint as last recorded.
    hints: HashMap<HintKey, Value>,
}

impl Recorder {
    pub fn new(store: &Store, room: i64, resumed: bool) -> Result<Self> {
        Ok(Self { room, resumed, known: store.known(room)?, hints: store.hints(room)? })
    }

    /// Records what one connection event led to. `event` is the event as it
    /// arrived, `late` whether it belongs to the slot's login.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        store: &Store,
        session: &Session,
        id: SlotId,
        death: Option<&Value>,
        ui: &[UiEvent],
        tracker: &[TrackerEvent],
        late: bool,
        now: i64,
    ) -> Result<News> {
        let mut news = News::default();
        let player = session.slot_view(id).and_then(|s| s.team.zip(s.slot));
        if let Some(p) = player {
            for e in tracker {
                match e {
                    TrackerEvent::Connected { checked, .. } => self.checks(store, session, id, p, checked, true, now)?,
                    TrackerEvent::Locations { ids, .. } => self.checks(store, session, id, p, ids, false, now)?,
                    _ => {}
                }
            }
        }
        for e in ui {
            match e {
                UiEvent::Received { items, .. } => {
                    if let Some(p) = player {
                        news.picked_up |= self.items(store, session, id, p, items, late, now)? && !late;
                    }
                }
                UiEvent::Hints { hints, .. } => {
                    if let Some(p) = player {
                        news.hints |= self.hints(store, p, hints, late, now)?;
                    }
                }
                UiEvent::Room(room) => news.goals.extend(self.goals(store, room, late, now)?),
                UiEvent::Message { entry } if entry.kind != MessageKind::Local => {
                    let time = entry.time as i64;
                    if let (MessageKind::DeathLink, Some(death)) = (entry.kind, death) {
                        let who = session.room_view().and_then(|r| source_player(&r, death["source"].as_str().unwrap_or("")));
                        store.add_event(self.room, time, "deathlink", who, &json!({"source": death["source"], "cause": death["cause"]}))?;
                    }
                    let data = json!({"kind": entry.kind, "parts": parts(&entry.parts)});
                    store.add_event(self.room, time, "message", None, &data)?;
                }
                _ => {}
            }
        }
        Ok(news)
    }

    #[allow(clippy::too_many_arguments)]
    fn checks(&mut self, store: &Store, session: &Session, id: SlotId, p: Player, ids: &[i64], late: bool, now: i64) -> Result<()> {
        let known = self.known.entry(p).or_default();
        let new: Vec<i64> = ids.iter().copied().filter(|l| !known.checks.contains(l)).collect();
        if new.is_empty() {
            return Ok(());
        }
        let list: Vec<Value> =
            session.own_locations(id, &new).into_iter().map(|(id, name, _)| json!({"id": id, "name": name})).collect();
        store.add_event(self.room, now, "check", Some(p), &event_data(list, late))?;
        known.checks.extend(new);
        Ok(())
    }

    /// Whether any were new.
    #[allow(clippy::too_many_arguments)]
    fn items(&mut self, store: &Store, session: &Session, id: SlotId, p: Player, items: &[ReceivedView], late: bool, now: i64) -> Result<bool> {
        let known = self.known.entry(p).or_default();
        let raw = session.ut_input(id).map(|i| i.items).unwrap_or_default();
        let list: Vec<Value> = items
            .iter()
            .filter(|i| i.index >= known.items)
            .map(|i| {
                // [item, location, player, flags]
                let ids = raw.get(i.index).copied().unwrap_or_default();
                json!({
                    "index": i.index, "id": ids[0], "name": i.item, "flags": i.flags,
                    "from": ids[2], "from_name": i.sender, "location": ids[1], "location_name": i.location,
                })
            })
            .collect();
        if list.is_empty() {
            return Ok(false);
        }
        known.items = items.iter().map(|i| i.index + 1).max().unwrap_or(0).max(known.items);
        store.add_event(self.room, now, "item", Some(p), &event_data(list, late)).map(|_| true)
    }

    /// Records hints that are new or changed (found, or another status). A
    /// hint reaches both the finder's and the receiver's login. Whether any were.
    fn hints(&mut self, store: &Store, p: Player, hints: &[HintView], late: bool, now: i64) -> Result<bool> {
        let mut list = Vec::new();
        for h in hints {
            let hint = json!({
                "item": h.item, "flags": h.item_flags, "to": h.receiving_player, "to_name": h.receiving,
                "from": h.finding_player, "from_name": h.finding, "location": h.location_id, "location_name": h.location,
                "entrance": h.entrance, "found": h.found, "status": h.status,
            });
            let key = (p.0, h.finding_player, h.location_id);
            if self.hints.get(&key) != Some(&hint) {
                list.push(hint.clone());
                self.hints.insert(key, hint);
            }
        }
        if list.is_empty() {
            return Ok(false);
        }
        store.add_event(self.room, now, "hint", Some(p), &event_data(list, late)).map(|_| true)
    }

    /// Per player, the progression items hinted for them and not found yet.
    pub fn hinted(&self) -> Hinted {
        let mut out = Hinted::new();
        for ((team, _, _), h) in &self.hints {
            let progression = h["flags"].as_i64().unwrap_or(0) & 1 != 0;
            if progression && h["found"] != json!(true) && let (Some(to), Some(item)) = (h["to"].as_i64(), h["item"].as_str()) {
                out.entry((*team, to)).or_default().insert(item.to_owned());
            }
        }
        out
    }

    /// Records goals not seen before; returns those worth telling people.
    fn goals(&mut self, store: &Store, room: &RoomView, late: bool, now: i64) -> Result<Vec<Player>> {
        let mut news = Vec::new();
        for p in room.players.iter().filter(|p| p.status == Some(GOAL)) {
            let known = self.known.entry((p.team, p.slot)).or_default();
            if !known.goal {
                known.goal = true;
                let data = if late { json!({"late": true}) } else { json!({}) };
                store.add_event(self.room, now, "goal", Some((p.team, p.slot)), &data)?;
                if !late || self.resumed {
                    news.push((p.team, p.slot));
                }
            }
        }
        Ok(news)
    }
}

fn event_data(list: Vec<Value>, late: bool) -> Value {
    if late { json!({"list": list, "late": true}) } else { json!({"list": list}) }
}

/// Message parts without the "is this me" marks, which depend on who asks.
fn parts(parts: &[Part]) -> Value {
    let mut v = json!(parts);
    for p in v.as_array_mut().into_iter().flatten() {
        if let Some(o) = p.as_object_mut() {
            o.remove("me");
        }
    }
    v
}

/// The player a death notice names. Games send the slot name or the alias,
/// which the server shows as "Alias (Name)".
fn source_player(room: &RoomView, source: &str) -> Option<Player> {
    let source = source.trim();
    let is = |name: &str| !name.is_empty() && name.eq_ignore_ascii_case(source);
    let matches = |name: &str| {
        is(name) || name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).is_some_and(|(alias, real)| is(alias) || is(real))
    };
    let mut found = room.players.iter().filter(|p| matches(&p.name));
    let first = found.next()?;
    // Two teams can use the same names; then it could be either.
    found.next().is_none().then_some((first.team, first.slot))
}

/// The death a packet reports, if it is one.
pub fn death_of(event: &ConnEvent) -> Option<Value> {
    match event {
        ConnEvent::Message(ServerMessage::Bounced { tags, data }) if tags.iter().any(|t| t == "DeathLink") => Some(data.clone()),
        _ => None,
    }
}

/// Lines about the relay's own logins, and the greeting each login gets:
/// not part of the room's history.
pub fn is_own_noise(event: &ConnEvent) -> bool {
    let ConnEvent::Message(ServerMessage::PrintJson(p)) = event else { return false };
    match p.print_type.as_deref() {
        Some("Tutorial") => true,
        Some("Join" | "Part") => p.data.iter().any(|d| d.text.as_deref().is_some_and(|t| t.contains(TAG))),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brigantine_ap::session::PlayerView;

    fn room(names: &[&str]) -> RoomView {
        RoomView {
            seed: "s".into(),
            server_version: None,
            hint_cost: 0,
            players: names
                .iter()
                .enumerate()
                .map(|(i, n)| PlayerView {
                    team: 0,
                    slot: i as i64 + 1,
                    name: (*n).into(),
                    game: "Clique".into(),
                    me: false,
                    status: None,
                })
                .collect(),
        }
    }

    #[test]
    fn finds_who_died() {
        let r = room(&["Ana", "Bobby (Bo)"]);
        assert_eq!(source_player(&r, "ana "), Some((0, 1)));
        assert_eq!(source_player(&r, "Bo"), Some((0, 2)));
        assert_eq!(source_player(&r, "Bobby"), Some((0, 2)));
        assert_eq!(source_player(&r, "Bobby (Bo)"), Some((0, 2)));
        assert_eq!(source_player(&r, "Cass"), None);
        assert_eq!(source_player(&r, ""), None);
        assert_eq!(source_player(&room(&["Ana", "Ana"]), "Ana"), None);
    }

    #[test]
    fn records_hints_once_and_when_they_change() {
        let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let room = store.open_room("x:1", "A", 0).unwrap().id;
        let hint = |location_id, found| HintView {
            receiving: "Ana".into(),
            receiving_me: false,
            finding: "Bo".into(),
            finding_me: false,
            item: "Key".into(),
            item_flags: 1,
            location: "Chest".into(),
            entrance: String::new(),
            found,
            status: if found { 40 } else { 30 },
            receiving_player: 1,
            finding_player: 2,
            location_id,
            can_update: false,
        };
        let count = |s: &Store| s.counts(room).unwrap().first().map_or(0, |c| c.1);
        let mut r = Recorder::new(&store, room, false).unwrap();
        r.hints(&store, (0, 1), &[hint(7, false), hint(8, false)], true, 1).unwrap();
        // The same hints from the finder's login.
        r.hints(&store, (0, 2), &[hint(7, false), hint(8, false)], true, 2).unwrap();
        assert_eq!(count(&store), 1);
        // After a restart only the change is news.
        let mut r = Recorder::new(&store, room, true).unwrap();
        assert_eq!(r.hinted()[&(0, 1)].len(), 1);
        r.hints(&store, (0, 1), &[hint(7, true), hint(8, false)], false, 3).unwrap();
        assert_eq!(r.hinted().len(), 1);
        r.hints(&store, (0, 1), &[hint(8, true)], false, 4).unwrap();
        assert!(r.hinted().is_empty());
        assert_eq!(count(&store), 3);
        let last = &store.recent(room, 1).unwrap()[0].data;
        assert_eq!((last["list"].as_array().unwrap().len(), &last["list"][0]["found"]), (1, &json!(true)));
        assert_eq!(store.hints(room).unwrap().len(), 2);
    }

    #[test]
    fn skips_its_own_lines_only() {
        let line = |kind: &str, text: &str| {
            ConnEvent::Message(serde_json::from_value(json!({"cmd": "PrintJSON", "type": kind, "data": [{"text": text}]})).unwrap())
        };
        assert!(is_own_noise(&line("Join", "Ana (Team #1) tracking Clique has joined. Client(0.6.8), ['Tracker', 'BrigantineRelay'].")));
        assert!(is_own_noise(&line("Tutorial", "Now that you are connected")));
        assert!(!is_own_noise(&line("Join", "Ana (Team #1) playing Clique has joined. Client(0.6.8), ['AP'].")));
        assert!(!is_own_noise(&line("Chat", "is BrigantineRelay on?")));
    }

    #[test]
    fn parts_drop_the_me_mark() {
        let v = parts(&[Part::Player { text: "Ana".into(), me: true }, Part::Text { text: "!".into() }]);
        assert_eq!(v, json!([{"type": "player", "text": "Ana"}, {"type": "text", "text": "!"}]));
    }
}
