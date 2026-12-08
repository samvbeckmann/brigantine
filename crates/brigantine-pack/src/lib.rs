//! PopTracker pack support: reading packs (folders or zips), their items,
//! maps, locations and layouts, and the tracker state they drive.
//!
//! Written from PopTracker's published pack format documentation.

pub mod jsonc;
pub mod library;
pub mod model;
pub mod pack;
pub mod rules;
pub mod runtime;
pub mod scan;
pub mod source;
pub mod tracker;

use std::path::PathBuf;

pub use library::{Library, scan as scan_library};
pub use model::{ItemDef, ItemKind, LocationDef, MapDef, Pin, SectionDef};
pub use pack::{Pack, PackFiles, PackInfo, VariantInfo};
pub use runtime::{AltExplain, ApInfo, ApPlayer, ItemCount, Levels, LuaItemLook, Outgoing, RuleExplain, Runtime, ScopeExplain, TermExplain};
pub use tracker::{Button, Changes, ItemState, SavedState, TrackerState};

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("{0}: no manifest.json found")]
    NoManifest(PathBuf),
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: not a readable zip: {1}")]
    Zip(PathBuf, String),
    #[error("{0}: invalid JSON: {1}")]
    Json(String, String),
    #[error("Lua: {0}")]
    Lua(String),
}
