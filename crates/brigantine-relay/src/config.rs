//! The relay's config file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    #[serde(default)]
    pub server: ServerConfig,
    /// The room and Discord sections are only read the first time; after
    /// that the admin page changes them.
    #[serde(default)]
    pub room: Option<RoomConfig>,
    #[serde(default)]
    pub logic: LogicConfig,
    #[serde(default)]
    pub discord: Option<DiscordConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LogicConfig {
    pub enabled: bool,
    pub archipelago_dir: String,
    /// Also announce in the room's chat.
    pub chat: bool,
}

impl Default for LogicConfig {
    fn default() -> Self {
        Self { enabled: true, archipelago_dir: String::new(), chat: false }
    }
}

/// Not `Debug`: the webhook's address is a secret.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscordConfig {
    pub webhook: String,
    /// Slot name to Discord user ID.
    #[serde(default)]
    pub players: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ServerConfig {
    /// The address the API listens on.
    pub listen: String,
    /// How players reach the API, for room links.
    pub public_url: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self { listen: "127.0.0.1:8787".into(), public_url: "http://localhost:8787".into() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomConfig {
    /// A room page (`https://…/room/<id>`) or a server (`host:port`).
    pub address: String,
    /// The slot to log in with first; a room page supplies one.
    #[serde(default)]
    pub slot: Option<String>,
    /// Archipelago has one password per room, not per slot.
    #[serde(default)]
    pub password: String,
}

fn default_data_dir() -> PathBuf {
    "relay-data".into()
}

impl Config {
    /// Reads the file; a relative `data_dir` is taken from its folder.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut config: Self = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        // For containers, where the config file is part of the image.
        if let Some(url) = std::env::var("BRIGANTINE_PUBLIC_URL").ok().filter(|u| !u.trim().is_empty()) {
            config.server.public_url = url.trim().to_owned();
        }
        config.data_dir = path.parent().unwrap_or(Path::new(".")).join(&config.data_dir);
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_loads() {
        let c = Config::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("relay.example.toml")).unwrap();
        assert!(c.data_dir.ends_with("relay-data"));
        let room = c.room.unwrap();
        assert!(room.address.contains("/room/"));
        assert_eq!(c.server.listen, ServerConfig::default().listen);
        assert_eq!(room.slot, None);
    }
}
