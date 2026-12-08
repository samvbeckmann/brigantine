use std::path::{Path, PathBuf};

/// Where Brigantine keeps its files.
///
/// * `config_root` (`%APPDATA%\Brigantine` on Windows) holds profiles.
/// * `cache_root` (`%LOCALAPPDATA%\Brigantine\cache`) holds data that can be
///   re-downloaded: DataPackages, PopTracker packs, decoded images.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_root: PathBuf,
    pub cache_root: PathBuf,
}

impl AppPaths {
    pub const APP_DIR: &'static str = "Brigantine";

    /// Standard per-user locations for the current platform.
    pub fn from_system() -> Option<Self> {
        Some(Self {
            config_root: dirs::config_dir()?.join(Self::APP_DIR),
            cache_root: dirs::data_local_dir()?.join(Self::APP_DIR).join("cache"),
        })
    }

    /// Everything under a single directory (tests, portable installs).
    pub fn under(root: &Path) -> Self {
        Self {
            config_root: root.join("config"),
            cache_root: root.join("cache"),
        }
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.config_root.join("profiles")
    }
}
