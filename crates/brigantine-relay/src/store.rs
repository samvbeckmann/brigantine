//! The relay's history, in one SQLite file.
//!
//! `events` is append-only and everything shown to anyone is worked out
//! from it, so new statistics also cover old rooms. An event marked `late`
//! happened at an unknown earlier time: its time is when the relay learned
//! of it, on connecting.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;

type Result<T> = rusqlite::Result<T>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS rooms (
    id        INTEGER PRIMARY KEY,
    source    TEXT NOT NULL,
    seed      TEXT NOT NULL,
    created   INTEGER NOT NULL,
    archived  INTEGER,
    last_seen INTEGER,
    token     TEXT,
    link      TEXT,
    trimmed   INTEGER
);
CREATE TABLE IF NOT EXISTS slots (
    room  INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    team  INTEGER NOT NULL,
    slot  INTEGER NOT NULL,
    name  TEXT NOT NULL,
    game  TEXT NOT NULL,
    total INTEGER,
    PRIMARY KEY (room, team, slot)
);
CREATE TABLE IF NOT EXISTS events (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    room INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    time INTEGER NOT NULL,
    kind TEXT NOT NULL,
    team INTEGER,
    slot INTEGER,
    data TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS events_by_room ON events (room, id);
CREATE INDEX IF NOT EXISTS events_by_kind ON events (room, kind, id);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
    token   TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

/// (team, slot)
pub type Player = (i64, i64);

/// A hint: team, finding slot, location id.
pub type HintKey = (i64, i64, i64);

/// What is already recorded for one player.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Known {
    pub checks: HashSet<i64>,
    pub items: usize,
    pub goal: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    pub id: i64,
    pub source: String,
    pub seed: String,
    pub created: i64,
    pub archived: Option<i64>,
    pub last_seen: Option<i64>,
    /// When its details were deleted, leaving what the graph is drawn from.
    pub trimmed: Option<i64>,
}

/// A recorded event, as the API sends it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub id: i64,
    pub time: i64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<i64>,
    pub data: Value,
}

/// Which events to read: after `since`, of `kinds` (all when empty), and at
/// most `limit`, oldest first.
/// An item a player received.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub item: String,
    /// Who found it; None when the server gave it.
    pub by: Option<String>,
    /// The player found it themself.
    pub own: bool,
    #[serde(skip)]
    pub progression: bool,
}

#[derive(Debug, Default, Clone)]
pub struct EventQuery {
    pub since: i64,
    pub kinds: Vec<String>,
    pub limit: usize,
    /// Feed lines only after this event, apart from the other kinds: they
    /// are most of a long history, and an app wants just the recent ones.
    pub messages_after: i64,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct PlayerStats {
    pub team: i64,
    pub slot: i64,
    pub name: String,
    pub game: String,
    pub checks: usize,
    pub total: Option<i64>,
    pub items: usize,
    /// Deathlinks this player sent.
    pub deaths: usize,
    /// The last check whose time is known.
    pub last_check: Option<i64>,
    pub goal: bool,
    /// The latest `logic` event: counts, or why there are none.
    pub logic: Option<Value>,
    /// The color the player picked, as "#rrggbb"; absent until they pick.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

pub struct Store {
    db: Connection,
    /// Told the id of each event added.
    pub added: Option<watch::Sender<i64>>,
}

const ROOM: &str = "SELECT id, source, seed, created, archived, last_seen, trimmed FROM rooms";

fn room_row(r: &rusqlite::Row) -> Result<Room> {
    Ok(Room { id: r.get(0)?, source: r.get(1)?, seed: r.get(2)?, created: r.get(3)?, archived: r.get(4)?, last_seen: r.get(5)?, trimmed: r.get(6)? })
}

fn event_row(r: &rusqlite::Row) -> Result<Event> {
    Ok(Event {
        id: r.get(0)?,
        time: r.get(1)?,
        kind: r.get(2)?,
        team: r.get(3)?,
        slot: r.get(4)?,
        data: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(SCHEMA)?;
        // Databases from before rooms had links.
        if db.prepare("SELECT token FROM rooms").is_err() {
            db.execute_batch("ALTER TABLE rooms ADD COLUMN token TEXT")?;
        }
        // And from before the admin page, which shows them again.
        if db.prepare("SELECT link FROM rooms").is_err() {
            db.execute_batch("ALTER TABLE rooms ADD COLUMN link TEXT")?;
        }
        // And from when old rooms were deleted whole.
        if db.prepare("SELECT trimmed FROM rooms").is_err() {
            db.execute_batch("ALTER TABLE rooms ADD COLUMN trimmed INTEGER")?;
        }
        Ok(Self { db, added: None })
    }

    /// Writes a complete copy to a new file; the relay can keep running.
    pub fn copy_to(&self, file: &Path) -> Result<()> {
        self.db.execute("VACUUM INTO ?1", [file.to_string_lossy()]).map(|_| ())
    }

    /// The room being followed, if any.
    pub fn active_room(&self) -> Result<Option<Room>> {
        self.db
            .query_row(&format!("{ROOM} WHERE archived IS NULL ORDER BY id DESC"), [], room_row)
            .optional()
    }

    /// The room if `token_hash` is its read token's.
    pub fn room_for(&self, id: i64, token_hash: &str) -> Result<Option<Room>> {
        self.db.query_row(&format!("{ROOM} WHERE id = ?1 AND token = ?2"), params![id, token_hash], room_row).optional()
    }

    /// Replaces a room's read token; links with the old one stop working.
    /// False when there is no such room.
    pub fn set_token(&self, room: i64, token_hash: &str, token: &str) -> Result<bool> {
        self.db.execute("UPDATE rooms SET token = ?2, link = ?3 WHERE id = ?1", params![room, token_hash, token]).map(|n| n > 0)
    }

    /// The room's read token, and whether it has one. Tokens from before
    /// the admin page are known only by their hash.
    pub fn token(&self, room: i64) -> Result<(Option<String>, bool)> {
        self.db.query_row("SELECT link, token IS NOT NULL FROM rooms WHERE id = ?1", [room], |r| Ok((r.get(0)?, r.get(1)?)))
    }

    /// A stored setting. A value that no longer reads counts as missing.
    pub fn get<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let text: Option<String> =
            self.db.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set(&self, key: &str, value: &impl Serialize) -> Result<()> {
        let text = serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        self.db.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![key, text]).map(|_| ())
    }

    pub fn add_session(&self, token_hash: &str, expires: i64, now: i64) -> Result<()> {
        self.db.execute("DELETE FROM sessions WHERE expires < ?1", [now])?;
        self.db.execute("INSERT INTO sessions (token, expires) VALUES (?1, ?2)", params![token_hash, expires]).map(|_| ())
    }

    pub fn has_session(&self, token_hash: &str, now: i64) -> Result<bool> {
        self.db.query_row("SELECT EXISTS (SELECT 1 FROM sessions WHERE token = ?1 AND expires >= ?2)", params![token_hash, now], |r| r.get(0))
    }

    /// Signs one session out, or all of them.
    pub fn end_sessions(&self, token_hash: Option<&str>) -> Result<()> {
        self.db.execute("DELETE FROM sessions WHERE ?1 IS NULL OR token = ?1", [token_hash]).map(|_| ())
    }

    /// Archives the active room unless it is the one at `source`.
    pub fn archive_except(&self, source: Option<&str>, now: i64) -> Result<()> {
        self.db
            .execute("UPDATE rooms SET archived = ?2 WHERE archived IS NULL AND (?1 IS NULL OR source <> ?1)", params![source, now])
            .map(|_| ())
    }

    /// Archived rooms, newest first.
    pub fn archived_rooms(&self) -> Result<Vec<Room>> {
        self.db.prepare(&format!("{ROOM} WHERE archived IS NOT NULL ORDER BY archived DESC"))?.query_map([], room_row)?.collect()
    }

    /// Deletes a room with its history. The active room is left alone.
    pub fn delete_room(&self, id: i64) -> Result<bool> {
        self.db.execute("DELETE FROM rooms WHERE id = ?1 AND archived IS NOT NULL", [id]).map(|n| n > 0)
    }

    /// Deletes the details of rooms archived before a time: chat, items,
    /// hints, names of checks and causes of death. What the graph and the
    /// counts come from stays for good. Returns how many rooms had any.
    pub fn trim_archived_before(&mut self, time: i64, now: i64) -> Result<usize> {
        let tx = self.db.transaction()?;
        let rooms: Vec<i64> = tx
            .prepare("SELECT id FROM rooms WHERE archived < ?1 AND trimmed IS NULL")?
            .query_map([time], |r| r.get(0))?
            .collect::<Result<_>>()?;
        for room in &rooms {
            // Kinds are listed to be kept, so a new one is not kept by accident.
            tx.execute(
                "DELETE FROM events WHERE room = ?1 AND kind NOT IN ('check', 'goal', 'deathlink', 'logic', 'gap', 'color')",
                [room],
            )?;
            tx.execute("UPDATE events SET data = '{}' WHERE room = ?1 AND kind = 'deathlink'", [room])?;
            let checks: Vec<(i64, String)> = tx
                .prepare("SELECT id, data FROM events WHERE room = ?1 AND kind = 'check'")?
                .query_map([room], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_>>()?;
            for (id, data) in checks {
                let mut data: Value = serde_json::from_str(&data).unwrap_or_default();
                // The ids tell which checks are news if the room is followed again.
                data["list"] = list(&data).map(|l| json!({"id": l["id"]})).collect();
                tx.execute("UPDATE events SET data = ?2 WHERE id = ?1", params![id, data.to_string()])?;
            }
            tx.execute("UPDATE rooms SET trimmed = ?2 WHERE id = ?1", params![room, now])?;
        }
        tx.commit()?;
        Ok(rooms.len())
    }

    /// The newest events, newest first.
    pub fn recent(&self, room: i64, limit: usize) -> Result<Vec<Event>> {
        self.db
            .prepare("SELECT id, time, kind, team, slot, data FROM events WHERE room = ?1 ORDER BY id DESC LIMIT ?2")?
            .query_map(params![room, limit as i64], event_row)?
            .collect()
    }

    pub fn events(&self, room: i64, q: &EventQuery) -> Result<Vec<Event>> {
        let kinds = json!(q.kinds).to_string();
        self.db
            .prepare(
                "SELECT id, time, kind, team, slot, data FROM events
                 WHERE room = ?1 AND id > ?2 AND (?3 = '[]' OR kind IN (SELECT value FROM json_each(?3)))
                   AND (kind <> 'message' OR id > ?5)
                 ORDER BY id LIMIT ?4",
            )?
            .query_map(params![room, q.since, kinds, q.limit as i64, q.messages_after], event_row)?
            .collect()
    }

    /// The event after which there are `n` feed lines.
    pub fn message_tail(&self, room: i64, n: usize) -> Result<i64> {
        self.db
            .query_row(
                "SELECT id FROM events
                 WHERE room = ?1 AND kind = 'message' ORDER BY id DESC LIMIT 1 OFFSET ?2",
                params![room, n as i64],
                |r| r.get(0),
            )
            .optional()
            .map(|id| id.unwrap_or(0))
    }

    /// The room's newest event.
    pub fn last_event(&self, room: i64) -> Result<i64> {
        self.db.query_row("SELECT COALESCE(MAX(id), 0) FROM events WHERE room = ?1", [room], |r| r.get(0))
    }

    /// The seed last seen at a source.
    pub fn seed_of(&self, source: &str) -> Result<Option<String>> {
        self.db.query_row("SELECT seed FROM rooms WHERE source = ?1 ORDER BY id DESC", [source], |r| r.get(0)).optional()
    }

    /// Makes (source, seed) the active room and archives any other. A room
    /// followed before picks up where it left off. Rooms are told apart by
    /// seed, so the same room at a new address stays one room.
    pub fn open_room(&mut self, source: &str, seed: &str, now: i64) -> Result<Room> {
        let tx = self.db.transaction()?;
        let id = tx
            .query_row("SELECT id FROM rooms WHERE seed = ?1 ORDER BY id DESC", [seed], |r| r.get::<_, i64>(0))
            .optional()?;
        let id = match id {
            Some(id) => {
                tx.execute("UPDATE rooms SET source = ?2, archived = NULL, trimmed = NULL WHERE id = ?1", params![id, source])?;
                id
            }
            None => {
                tx.execute("INSERT INTO rooms (source, seed, created) VALUES (?1, ?2, ?3)", params![source, seed, now])?;
                tx.last_insert_rowid()
            }
        };
        tx.execute("UPDATE rooms SET archived = ?2 WHERE id <> ?1 AND archived IS NULL", params![id, now])?;
        tx.commit()?;
        Ok(self.active_room()?.expect("just made active"))
    }

    pub fn seen(&self, room: i64, now: i64) -> Result<()> {
        self.db.execute("UPDATE rooms SET last_seen = ?2 WHERE id = ?1", params![room, now]).map(|_| ())
    }

    /// Adds or updates a slot; a missing total keeps the one known.
    pub fn put_slot(&self, room: i64, (team, slot): Player, name: &str, game: &str, total: Option<i64>) -> Result<()> {
        self.db
            .execute(
                "INSERT INTO slots (room, team, slot, name, game, total) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT DO UPDATE SET name = ?4, game = ?5, total = COALESCE(?6, total)",
                params![room, team, slot, name, game, total],
            )
            .map(|_| ())
    }

    pub fn add_event(&self, room: i64, time: i64, kind: &str, player: Option<Player>, data: &Value) -> Result<i64> {
        self.db.execute(
            "INSERT INTO events (room, time, kind, team, slot, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![room, time, kind, player.map(|p| p.0), player.map(|p| p.1), data.to_string()],
        )?;
        let id = self.db.last_insert_rowid();
        if let Some(tx) = &self.added {
            tx.send_replace(id);
        }
        Ok(id)
    }

    /// Calls `f` with (time, player, data) for each event of a kind, oldest first.
    fn each(&self, room: i64, kind: &str, mut f: impl FnMut(i64, Option<Player>, Value)) -> Result<()> {
        let mut st = self.db.prepare("SELECT time, team, slot, data FROM events WHERE room = ?1 AND kind = ?2 ORDER BY id")?;
        let mut rows = st.query(params![room, kind])?;
        while let Some(r) = rows.next()? {
            let player = r.get::<_, Option<i64>>(1)?.zip(r.get::<_, Option<i64>>(2)?);
            f(r.get(0)?, player, serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default());
        }
        Ok(())
    }

    /// Rebuilds what is recorded per player, so a restart records only news.
    pub fn known(&self, room: i64) -> Result<HashMap<Player, Known>> {
        let mut out: HashMap<Player, Known> = HashMap::new();
        self.each(room, "check", |_, p, data| {
            let Some(p) = p else { return };
            out.entry(p).or_default().checks.extend(list(&data).filter_map(|l| l["id"].as_i64()));
        })?;
        self.each(room, "item", |_, p, data| {
            let Some(p) = p else { return };
            let k = out.entry(p).or_default();
            k.items = k.items.max(list(&data).filter_map(|i| i["index"].as_u64()).max().map_or(0, |m| m as usize + 1));
        })?;
        self.each(room, "goal", |_, p, _| {
            if let Some(p) = p {
                out.entry(p).or_default().goal = true;
            }
        })?;
        Ok(out)
    }

    /// Every hint as last recorded.
    pub fn hints(&self, room: i64) -> Result<HashMap<HintKey, Value>> {
        let mut out = HashMap::new();
        self.each(room, "hint", |_, p, data| {
            let Some((team, _)) = p else { return };
            for h in list(&data) {
                if let Some((from, location)) = h["from"].as_i64().zip(h["location"].as_i64()) {
                    out.insert((team, from, location), h.clone());
                }
            }
        })?;
        Ok(out)
    }

    /// Everyone who has been in go mode, by the logic recorded.
    pub fn gone(&self, room: i64) -> Result<HashSet<Player>> {
        self.db
            .prepare("SELECT DISTINCT team, slot FROM events WHERE room = ?1 AND kind = 'logic' AND json_extract(data, '$.goal') = 'in'")?
            .query_map([room], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    /// The items a player received as numbers `range` (from 0), in order.
    pub fn items(&self, room: i64, player: Player, range: std::ops::Range<usize>) -> Result<Vec<Found>> {
        let mut out = Vec::new();
        self.each(room, "item", |_, p, data| {
            if p == Some(player) {
                out.extend(list(&data).filter(|i| i["index"].as_u64().is_some_and(|n| range.contains(&(n as usize)))).map(|i| Found {
                    item: i["name"].as_str().unwrap_or("an item").to_owned(),
                    by: i["from_name"].as_str().filter(|_| i["from"] != json!(0)).map(str::to_owned),
                    own: i["from"].as_i64() == Some(player.1),
                    progression: i["flags"].as_i64().unwrap_or(0) & 1 == 1,
                }));
            }
        })?;
        Ok(out)
    }

    pub fn stats(&self, room: i64) -> Result<Vec<PlayerStats>> {
        let mut out: Vec<(Player, PlayerStats)> = self
            .db
            .prepare("SELECT team, slot, name, game, total FROM slots WHERE room = ?1 ORDER BY team, slot")?
            .query_map([room], |r| {
                Ok((
                    (r.get(0)?, r.get(1)?),
                    PlayerStats { team: r.get(0)?, slot: r.get(1)?, name: r.get(2)?, game: r.get(3)?, total: r.get(4)?, ..Default::default() },
                ))
            })?
            .collect::<Result<_>>()?;
        let known = self.known(room)?;
        for (p, s) in &mut out {
            if let Some(k) = known.get(p) {
                (s.checks, s.items, s.goal) = (k.checks.len(), k.items, k.goal);
            }
        }
        let logic: Vec<(Player, String)> = self
            .db
            // SQLite takes the other columns from the row with the MAX.
            .prepare("SELECT team, slot, data, MAX(id) FROM events WHERE room = ?1 AND kind = 'logic' GROUP BY team, slot")?
            .query_map([room], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?
            .collect::<Result<_>>()?;
        for (p, data) in logic {
            if let Some((_, s)) = out.iter_mut().find(|(q, _)| *q == p) {
                s.logic = serde_json::from_str(&data).ok();
            }
        }
        let mut with = |p: Option<Player>, f: &mut dyn FnMut(&mut PlayerStats)| {
            if let Some((_, s)) = out.iter_mut().find(|(q, _)| Some(*q) == p) {
                f(s);
            }
        };
        self.each(room, "deathlink", |_, p, _| with(p, &mut |s| s.deaths += 1))?;
        self.each(room, "color", |_, p, data| with(p, &mut |s| s.color = data["color"].as_str().map(str::to_owned)))?;
        self.each(room, "check", |t, p, data| {
            if data["late"] != json!(true) {
                with(p, &mut |s| s.last_check = Some(t));
            }
        })?;
        Ok(out.into_iter().map(|(_, s)| s).collect())
    }

    /// A slot's name and game.
    pub fn slot(&self, room: i64, (team, slot): Player) -> Result<Option<(String, String)>> {
        self.db
            .query_row("SELECT name, game FROM slots WHERE room = ?1 AND team = ?2 AND slot = ?3", params![room, team, slot], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
    }

    /// Records the color a player picked. Unknown slots, archived rooms and
    /// the color they already have are ignored; returns whether it is news.
    pub fn set_color(&self, room: i64, player: Player, color: &str, now: i64) -> Result<bool> {
        if self.slot(room, player)?.is_none() || self.active_room()?.is_none_or(|r| r.id != room) {
            return Ok(false);
        }
        let last: Option<String> = self
            .db
            .query_row(
                "SELECT data FROM events WHERE room = ?1 AND kind = 'color' AND team = ?2 AND slot = ?3 ORDER BY id DESC LIMIT 1",
                params![room, player.0, player.1],
                |r| r.get(0),
            )
            .optional()?;
        let data = json!({"color": color});
        let text = data.to_string();
        if last.is_some_and(|l| l == text) {
            return Ok(false);
        }
        self.add_event(room, now, "color", Some(player), &data).map(|_| true)
    }

    /// Whether every player in the room has reached their goal.
    pub fn all_done(&self, room: i64) -> Result<bool> {
        self.db.query_row(
            "SELECT COUNT(*) > 0 AND SUM(EXISTS (SELECT 1 FROM events e WHERE e.room = s.room AND e.kind = 'goal'
                 AND e.team = s.team AND e.slot = s.slot)) = COUNT(*) FROM slots s WHERE s.room = ?1",
            [room],
            |r| r.get::<_, Option<bool>>(0),
        )
        .map(|b| b.unwrap_or(false))
    }

    /// How many events of each kind a room has.
    pub fn counts(&self, room: i64) -> Result<Vec<(String, i64)>> {
        self.db
            .prepare("SELECT kind, COUNT(*) FROM events WHERE room = ?1 GROUP BY kind ORDER BY kind")?
            .query_map([room], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }
}

/// The entries of a check or item event.
fn list(data: &Value) -> impl Iterator<Item = &Value> {
    data["list"].as_array().into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::init(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn one_room_is_active_and_old_ones_resume() {
        let mut s = store();
        assert_eq!(s.active_room().unwrap(), None);
        let a = s.open_room("x:1", "A", 10).unwrap();
        s.seen(a.id, 20).unwrap();
        let b = s.open_room("x:1", "B", 30).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(s.active_room().unwrap().unwrap().seed, "B");
        // Same seed on another port: the same room, with its history.
        let again = s.open_room("x:2", "A", 40).unwrap();
        assert_eq!((again.id, again.last_seen, again.source.as_str()), (a.id, Some(20), "x:2"));
    }

    #[test]
    fn events_page_by_cursor_and_kind() {
        let mut s = store();
        let r = s.open_room("x:1", "A", 0).unwrap().id;
        let other = s.open_room("x:1", "B", 0).unwrap().id;
        for i in 0..6 {
            s.add_event(r, i, if i % 2 == 0 { "message" } else { "check" }, None, &json!({"n": i})).unwrap();
        }
        s.add_event(other, 9, "message", None, &json!({})).unwrap();
        let get = |since, kinds: &[&str], limit| {
            let kinds = kinds.iter().map(|k| k.to_string()).collect();
            s.events(r, &EventQuery { since, kinds, limit, messages_after: 0 }).unwrap().iter().map(|e| e.time).collect::<Vec<_>>()
        };
        assert_eq!(get(0, &[], 10), [0, 1, 2, 3, 4, 5]);
        assert_eq!(get(0, &["message"], 2), [0, 2]);
        assert_eq!(get(3, &["message", "check"], 10), [3, 4, 5]);
        // The last two feed lines, and every check.
        let messages_after = s.message_tail(r, 2).unwrap();
        let q = EventQuery { limit: 10, messages_after, ..Default::default() };
        assert_eq!(s.events(r, &q).unwrap().iter().map(|e| e.time).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert_eq!(s.message_tail(r, 3).unwrap(), 0);
        assert_eq!(s.last_event(r).unwrap(), 6);
    }

    #[test]
    fn tokens_open_only_their_room() {
        let mut s = store();
        let a = s.open_room("x:1", "A", 0).unwrap().id;
        let b = s.open_room("x:1", "B", 0).unwrap().id;
        assert_eq!(s.room_for(a, "").unwrap(), None);
        assert!(s.set_token(a, "h1", "t1").unwrap());
        assert_eq!(s.room_for(a, "h1").unwrap().unwrap().seed, "A");
        assert_eq!(s.room_for(b, "h1").unwrap(), None);
        assert!(s.set_token(a, "h2", "t2").unwrap());
        assert_eq!(s.token(a).unwrap(), (Some("t2".into()), true));
        assert_eq!(s.room_for(a, "h1").unwrap(), None);
    }

    #[test]
    fn known_and_stats_come_from_events() {
        let mut s = store();
        let r = s.open_room("x:1", "A", 0).unwrap().id;
        let ana = Some((0, 1));
        s.put_slot(r, (0, 1), "Ana", "Clique", Some(5)).unwrap();
        s.put_slot(r, (0, 1), "Ana", "Clique", None).unwrap();
        s.put_slot(r, (0, 2), "Bo", "Clique", None).unwrap();
        s.add_event(r, 100, "check", ana, &json!({"late": true, "list": [{"id": 7}, {"id": 8}]})).unwrap();
        s.add_event(r, 200, "check", ana, &json!({"list": [{"id": 9}]})).unwrap();
        s.add_event(r, 300, "check", ana, &json!({"late": true, "list": [{"id": 10}]})).unwrap();
        s.add_event(r, 210, "item", ana, &json!({"list": [{"index": 0}, {"index": 1}]})).unwrap();
        s.add_event(r, 220, "deathlink", ana, &json!({"source": "Ana"})).unwrap();
        s.add_event(r, 221, "deathlink", None, &json!({"source": "?"})).unwrap();
        s.add_event(r, 230, "goal", ana, &json!({})).unwrap();
        s.add_event(r, 240, "logic", ana, &json!({"in_logic": 3})).unwrap();
        s.add_event(r, 250, "logic", ana, &json!({"in_logic": 5})).unwrap();

        let k = &s.known(r).unwrap()[&(0, 1)];
        assert_eq!((k.checks.len(), k.items, k.goal), (4, 2, true));
        let stats = s.stats(r).unwrap();
        assert_eq!(
            stats[0],
            PlayerStats {
                team: 0,
                slot: 1,
                name: "Ana".into(),
                game: "Clique".into(),
                checks: 4,
                total: Some(5),
                items: 2,
                deaths: 1,
                last_check: Some(200),
                goal: true,
                logic: Some(json!({"in_logic": 5})),
                color: None,
            }
        );
        assert!(!s.all_done(r).unwrap());
        s.add_event(r, 260, "goal", Some((0, 2)), &json!({})).unwrap();
        assert!(s.all_done(r).unwrap());
        assert_eq!(s.slot(r, (0, 2)).unwrap(), Some(("Bo".into(), "Clique".into())));
        assert_eq!((stats[1].name.as_str(), stats[1].checks), ("Bo", 0));
    }

    #[test]
    fn the_last_color_picked_counts() {
        let mut s = store();
        let r = s.open_room("x:1", "A", 0).unwrap().id;
        s.put_slot(r, (0, 1), "Ana", "Clique", None).unwrap();
        s.put_slot(r, (0, 2), "Bo", "Clique", None).unwrap();
        let colors = |s: &Store| s.stats(r).unwrap().into_iter().map(|p| p.color).collect::<Vec<_>>();
        assert_eq!(colors(&s), [None, None]);
        assert!(s.set_color(r, (0, 1), "#112233", 1).unwrap());
        assert!(!s.set_color(r, (0, 1), "#112233", 2).unwrap(), "the same again is no news");
        assert!(s.set_color(r, (0, 1), "#445566", 3).unwrap());
        assert_eq!(colors(&s), [Some("#445566".into()), None]);
        assert!(!s.set_color(r, (0, 9), "#112233", 5).unwrap(), "no such slot");
        s.open_room("x:1", "B", 6).unwrap();
        assert!(!s.set_color(r, (0, 2), "#112233", 7).unwrap(), "an archived room stays as it was");
    }

    #[test]
    fn archives_and_deletes_rooms() {
        let mut s = Store::open(Path::new(":memory:")).unwrap();
        let a = s.open_room("x:1", "A", 10).unwrap().id;
        s.add_event(a, 11, "goal", None, &json!({})).unwrap();
        s.archive_except(Some("x:1"), 20).unwrap();
        assert!(!s.delete_room(a).unwrap(), "the active room stays");
        s.archive_except(Some("x:2"), 20).unwrap();
        assert_eq!(s.active_room().unwrap(), None);
        assert_eq!(s.archived_rooms().unwrap().len(), 1);
        assert!(s.delete_room(a).unwrap());
        assert_eq!(s.last_event(a).unwrap(), 0);
    }

    #[test]
    fn trimming_keeps_what_the_graph_needs() {
        let mut s = store();
        let r = s.open_room("x:1", "A", 0).unwrap().id;
        let ana = Some((0, 1));
        s.put_slot(r, (0, 1), "Ana", "Clique", Some(5)).unwrap();
        s.add_event(r, 1, "check", ana, &json!({"late": true, "list": [{"id": 7, "name": "Secret"}, {"id": 8, "name": "Secret"}]})).unwrap();
        s.add_event(r, 2, "check", ana, &json!({"list": [{"id": 9, "name": "Secret"}]})).unwrap();
        s.add_event(r, 3, "deathlink", ana, &json!({"source": "Ana", "cause": "Secret"})).unwrap();
        s.add_event(r, 4, "logic", ana, &json!({"in_logic": 3})).unwrap();
        s.add_event(r, 5, "gap", None, &json!({"start": 4, "end": 5})).unwrap();
        s.add_event(r, 6, "color", ana, &json!({"color": "#112233"})).unwrap();
        s.add_event(r, 7, "goal", ana, &json!({})).unwrap();
        let before = s.stats(r).unwrap();
        for kind in ["message", "item", "hint", "announce", "something new"] {
            s.add_event(r, 8, kind, ana, &json!({"list": [{"index": 0, "name": "Secret"}]})).unwrap();
        }

        assert_eq!(s.trim_archived_before(100, 100).unwrap(), 0, "the active room stays whole");
        s.archive_except(None, 20).unwrap();
        assert_eq!(s.trim_archived_before(20, 100).unwrap(), 0, "not yet old enough");
        assert_eq!(s.trim_archived_before(21, 100).unwrap(), 1);
        assert_eq!(s.trim_archived_before(21, 200).unwrap(), 0, "only once");
        assert_eq!(s.archived_rooms().unwrap()[0].trimmed, Some(100));

        let left = s.events(r, &EventQuery { limit: 100, ..Default::default() }).unwrap();
        assert_eq!(left.iter().map(|e| e.time).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(left[0].data, json!({"late": true, "list": [{"id": 7}, {"id": 8}]}));
        assert!(!json!(left).to_string().contains("Secret"));
        assert_eq!(s.stats(r).unwrap(), before);

        // Followed again, it knows its checks and records the rest anew.
        assert_eq!(s.open_room("x:2", "A", 300).unwrap().trimmed, None);
        let k = &s.known(r).unwrap()[&(0, 1)];
        assert_eq!((k.checks.len(), k.items, k.goal), (3, 0, true));
    }

    #[test]
    fn sessions_expire_and_end() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        s.add_session("a", 100, 0).unwrap();
        s.add_session("b", 100, 0).unwrap();
        assert!(s.has_session("a", 100).unwrap() && !s.has_session("a", 101).unwrap());
        s.end_sessions(Some("a")).unwrap();
        assert!(!s.has_session("a", 0).unwrap() && s.has_session("b", 0).unwrap());
        s.end_sessions(None).unwrap();
        assert!(!s.has_session("b", 0).unwrap());
    }
}
