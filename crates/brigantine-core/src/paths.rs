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

    /// Brigantine's own pack folder, searched after PopTracker's.
    pub fn packs_dir(&self) -> PathBuf {
        self.config_root.join("packs")
    }

    pub fn datapackage_dir(&self) -> PathBuf {
        self.cache_root.join("datapackage")
    }

    /// This install's Archipelago client UUID, created on first use. The
    /// server uses it to tell clients apart; it carries no personal data.
    pub fn client_uuid(&self) -> std::io::Result<String> {
        let path = self.config_root.join("client-uuid");
        if let Some(existing) = crate::fsutil::read_optional(&path)? {
            let existing = existing.trim();
            if !existing.is_empty() {
                return Ok(existing.to_owned());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        crate::fsutil::write_atomic(&path, id.as_bytes())?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_uuid_is_stable() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::under(tmp.path());
        let a = paths.client_uuid().unwrap();
        assert_eq!(a.len(), 36);
        assert_eq!(paths.client_uuid().unwrap(), a);
    }
}
