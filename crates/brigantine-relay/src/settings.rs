//! What the admin page can change, kept in the database.
//!
//! The config file's room and Discord sections only fill these in the first
//! time; from then on the admin page is where they are changed.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::store::Store;

/// The room to follow. Not `Debug`: it holds the room's password.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomSettings {
    /// A room page (`https://…/room/<id>`) or a server (`host:port`).
    pub address: String,
    /// The slot to log in with first; a room page supplies one.
    #[serde(default)]
    pub slot: Option<String>,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub paused: bool,
}

/// Who plays a slot: one of the saved people.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub user_id: String,
    /// From before people were saved: a note of who that is.
    #[serde(default, skip_serializing)]
    pub label: String,
    pub tag: bool,
}

/// Not `Debug`: the webhook's address is a secret.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub webhook: Option<String>,
    pub post_logic: bool,
    pub post_goals: bool,
    /// Also announce in the room's chat.
    pub chat: bool,
    /// How long archived rooms keep more than their graph; 0 is forever.
    pub keep_days: u32,
    /// Everyone on Discord the relay knows: user ID to name.
    pub people: BTreeMap<String, String>,
    /// By slot name, so they carry over to the next room.
    pub players: BTreeMap<String, Link>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { webhook: None, post_logic: true, post_goals: true, chat: false, keep_days: 30, people: BTreeMap::new(), players: BTreeMap::new() }
    }
}

impl Settings {
    pub fn link(&self, name: &str) -> Option<&Link> {
        self.players.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, l)| l)
    }

    /// Saves whoever a slot is linked to but nobody named yet, under their
    /// note or else the slot's name.
    fn name_people(&mut self) {
        for (slot, link) in &mut self.players {
            let label = std::mem::take(&mut link.label);
            let name = if label.is_empty() { slot.clone() } else { label };
            self.people.entry(link.user_id.clone()).or_insert(name);
        }
    }

    /// Forgets someone, and with that who their slots belong to.
    pub fn remove_person(&mut self, user_id: &str) {
        self.people.remove(user_id);
        self.players.retain(|_, l| l.user_id != user_id);
    }

    pub fn set_link(&mut self, name: &str, link: Option<Link>) {
        self.players.retain(|n, _| !n.eq_ignore_ascii_case(name));
        if let Some(l) = link {
            self.players.insert(name.to_owned(), l);
        }
    }
}

pub const ROOM: &str = "room";
const SETTINGS: &str = "settings";

/// The settings as they are now, shared by everything that follows them.
#[derive(Clone, Default)]
pub struct Live(Arc<RwLock<Settings>>);

impl Live {
    pub fn get(&self) -> Settings {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reads the database, filling it from the config the first time.
    pub fn load(store: &Store, config: &Config) -> rusqlite::Result<Self> {
        let settings = match store.get::<Settings>(SETTINGS)? {
            Some(mut s) => {
                s.name_people();
                s
            }
            None => {
                let mut s = Settings { chat: config.logic.chat, ..Default::default() };
                if let Some(d) = &config.discord {
                    s.webhook = Some(d.webhook.clone());
                    for (name, id) in &d.players {
                        s.set_link(name, Some(Link { user_id: id.clone(), label: String::new(), tag: true }));
                    }
                }
                s.name_people();
                store.set(SETTINGS, &s)?;
                s
            }
        };
        if let Some(r) = &config.room
            && store.get::<serde_json::Value>(ROOM)?.is_none()
        {
            let room = RoomSettings { address: r.address.clone(), slot: r.slot.clone(), password: r.password.clone(), paused: false };
            store.set(ROOM, &Some(room))?;
        }
        Ok(Self(Arc::new(RwLock::new(settings))))
    }

    /// Changes the settings, in the database first.
    pub fn change(&self, store: &Store, f: impl FnOnce(&mut Settings)) -> rusqlite::Result<()> {
        let mut now = self.0.write().unwrap_or_else(|e| e.into_inner());
        let mut next = now.clone();
        f(&mut next);
        store.set(SETTINGS, &next)?;
        *now = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_fills_settings_once() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let config = |webhook: &str, room: &str| -> Config {
            toml::from_str(&format!(
                "[room]\naddress = '{room}'\n[discord]\nwebhook = '{webhook}'\n[discord.players]\nMal = '123456789012345678'"
            ))
            .unwrap()
        };
        let live = Live::load(&store, &config("a", "x:1")).unwrap();
        assert_eq!(live.get().webhook.as_deref(), Some("a"));
        assert!(live.get().link("MAL").unwrap().tag);
        assert_eq!(live.get().people["123456789012345678"], "Mal");
        live.change(&store, |s| s.set_link("mal", None)).unwrap();
        // The admin page's changes win over the file from then on, also
        // when the room was taken away.
        store.set(ROOM, &None::<RoomSettings>).unwrap();
        let live = Live::load(&store, &config("b", "x:2")).unwrap();
        assert_eq!(live.get().webhook.as_deref(), Some("a"));
        assert!(live.get().link("Mal").is_none());
        assert_eq!(live.get().people.len(), 1, "still known without a slot");
        assert!(store.get::<Option<RoomSettings>>(ROOM).unwrap().unwrap().is_none());
    }

    #[test]
    fn people_come_from_notes_and_can_be_forgotten() {
        let mut s: Settings = serde_json::from_str(
            r#"{"players": {"Mal": {"user_id": "1", "label": "Pat", "tag": true}, "Dave": {"user_id": "2", "tag": false}, "Alt": {"user_id": "1", "tag": true}}}"#,
        )
        .unwrap();
        s.people.insert("2".into(), "David".into());
        s.name_people();
        assert_eq!(s.people["2"], "David");
        assert_eq!(s.people.len(), 2);
        s.remove_person("1");
        assert!(s.link("Mal").is_none() && s.link("Alt").is_none() && s.link("Dave").is_some());
    }
}
