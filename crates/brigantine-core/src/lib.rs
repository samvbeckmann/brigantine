//! Brigantine's core, independent of the Tauri shell so it can be unit tested.

pub mod paths;
pub mod profile;
pub mod settings;

pub mod fsutil;

pub use paths::AppPaths;
pub use profile::{Profile, ProfileError, ProfileInfo, ProfileStore};
pub use settings::{PackChoice, SavedConnection, Settings};
