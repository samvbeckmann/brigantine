use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Per-profile user settings, stored as `settings.toml`.
///
/// Every field has a default so that older files keep loading as fields are
/// added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct Settings {
    /// UI zoom factor, 1.0 = 100%.
    pub ui_scale: f64,
    /// Hide server address and port in the UI.
    pub streamer_mode: bool,
    /// Server address last connected to, e.g. `archipelago.gg:38281`.
    pub server: String,
    /// Slots to (re)connect to on that server.
    pub connections: Vec<SavedConnection>,
    /// The PopTracker pack shown in the map and item panels.
    pub pack: Option<PackChoice>,
    /// The Archipelago install used for Universal Tracker logic; empty
    /// means find it automatically.
    pub archipelago_dir: String,
    /// Other rooms connected to before, most recent first, with their
    /// slots, so switching back brings the slots back.
    pub rooms: Vec<SavedRoom>,
    /// The pack last opened for each game, keyed by the game's name in
    /// lower case, so connecting a slot of that game reopens it.
    pub packs_by_game: BTreeMap<String, PackChoice>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            streamer_mode: false,
            server: String::new(),
            connections: Vec::new(),
            pack: None,
            archipelago_dir: String::new(),
            rooms: Vec::new(),
            packs_by_game: BTreeMap::new(),
        }
    }
}

/// A slot the user connects to. Passwords are not stored here; they will live
/// in the OS credential store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedConnection {
    pub slot: String,
    #[serde(default = "default_true")]
    pub auto_connect: bool,
    /// The user plays this slot (see SlotView::me). Profiles saved before
    /// this existed treated every slot as theirs.
    #[serde(default = "default_true")]
    pub me: bool,
}

/// A room connected to before: its address and the slots used there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedRoom {
    pub server: String,
    #[serde(default)]
    pub connections: Vec<SavedConnection>,
}

fn default_true() -> bool {
    true
}

/// A pack by file or folder path, and the variant to load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackChoice {
    pub path: String,
    #[serde(default)]
    pub variant: String,
}
