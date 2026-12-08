//! Data packages map item and location ids to names, per game. They are
//! large, so they are cached on disk keyed by the checksum the server
//! announces in RoomInfo, and only missing or outdated games are requested.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use crate::protocol::GameData;

/// Id → name lookups for one game.
#[derive(Debug, Default)]
pub struct GameNames {
    pub checksum: Option<String>,
    pub items: HashMap<i64, String>,
    pub locations: HashMap<i64, String>,
}

impl GameNames {
    pub fn from_data(data: &GameData) -> Self {
        Self {
            checksum: data.checksum.clone(),
            items: data
                .item_name_to_id
                .iter()
                .map(|(n, &id)| (id, n.clone()))
                .collect(),
            locations: data
                .location_name_to_id
                .iter()
                .map(|(n, &id)| (id, n.clone()))
                .collect(),
        }
    }
}

/// Shared, thread-safe cache of data packages, backed by a directory.
#[derive(Debug)]
pub struct DataPackageCache {
    dir: Option<PathBuf>,
    games: RwLock<HashMap<String, Arc<GameNames>>>,
}

impl DataPackageCache {
    /// A cache that persists to `dir` (created on first write).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Some(dir.into()),
            games: RwLock::default(),
        }
    }

    /// A cache that lives only in memory (tests).
    pub fn in_memory() -> Self {
        Self {
            dir: None,
            games: RwLock::default(),
        }
    }

    pub fn get(&self, game: &str) -> Option<Arc<GameNames>> {
        self.games.read().unwrap().get(game).cloned()
    }

    /// Games from `games` that are not cached with the given checksum. Loads
    /// matching entries from disk into memory along the way. Games without a
    /// checksum are always requested, since their cache cannot be validated.
    pub fn missing(&self, games: &[String], checksums: &HashMap<String, String>) -> Vec<String> {
        games
            .iter()
            .filter(|game| {
                let Some(sum) = checksums.get(*game) else {
                    return true;
                };
                if self
                    .get(game)
                    .is_some_and(|g| g.checksum.as_ref() == Some(sum))
                {
                    return false;
                }
                !self.load_from_disk(game, sum)
            })
            .cloned()
            .collect()
    }

    fn file_for(dir: &Path, game: &str, checksum: &str) -> PathBuf {
        let safe: String = game
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let sum: String = checksum
            .chars()
            .filter(|c| c.is_ascii_hexdigit())
            .take(64)
            .collect();
        dir.join(format!("{safe}-{sum}.json"))
    }

    fn load_from_disk(&self, game: &str, checksum: &str) -> bool {
        let Some(dir) = &self.dir else { return false };
        let Ok(text) = fs::read_to_string(Self::file_for(dir, game, checksum)) else {
            return false;
        };
        match serde_json::from_str::<GameData>(&text) {
            Ok(data) if data.checksum.as_deref() == Some(checksum) => {
                self.insert_memory(game, &data);
                true
            }
            _ => false,
        }
    }

    fn insert_memory(&self, game: &str, data: &GameData) {
        self.games
            .write()
            .unwrap()
            .insert(game.to_owned(), Arc::new(GameNames::from_data(data)));
    }

    /// Stores freshly received game data in memory and, if it has a
    /// checksum, on disk. Disk errors are logged and otherwise ignored: the
    /// cache only saves bandwidth.
    pub fn insert(&self, game: &str, data: &GameData) {
        self.insert_memory(game, data);
        let (Some(dir), Some(sum)) = (&self.dir, &data.checksum) else {
            return;
        };
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(dir)?;
            let path = Self::file_for(dir, game, sum);
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec(data).expect("GameData serializes"))?;
            fs::rename(tmp, path)
        };
        if let Err(e) = write() {
            log::warn!("could not cache data package for {game}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(sum: &str) -> GameData {
        GameData {
            item_name_to_id: [("Sword".to_owned(), 10)].into(),
            location_name_to_id: [("Chest".to_owned(), 20)].into(),
            checksum: Some(sum.to_owned()),
        }
    }

    #[test]
    fn caches_by_checksum_across_instances() {
        let tmp = tempfile::tempdir().unwrap();
        let sums: HashMap<String, String> = [("Game A".to_owned(), "ab12".to_owned())].into();
        let games = vec!["Game A".to_owned(), "Unchecked".to_owned()];

        let cache = DataPackageCache::new(tmp.path());
        assert_eq!(cache.missing(&games, &sums), games);
        cache.insert("Game A", &data("ab12"));
        assert_eq!(cache.get("Game A").unwrap().items[&10], "Sword");

        // A new instance finds it on disk.
        let fresh = DataPackageCache::new(tmp.path());
        assert_eq!(fresh.missing(&games, &sums), vec!["Unchecked".to_owned()]);
        assert_eq!(fresh.get("Game A").unwrap().locations[&20], "Chest");

        // A changed checksum invalidates it.
        let changed: HashMap<String, String> = [("Game A".to_owned(), "ff00".to_owned())].into();
        assert_eq!(
            fresh.missing(&games[..1], &changed),
            vec!["Game A".to_owned()]
        );
    }
}
