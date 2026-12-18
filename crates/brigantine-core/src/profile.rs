//! Profiles: independent sets of settings and window layout, so one install
//! can follow several multiworlds (e.g. an async and a sync) side by side.
//!
//! On disk:
//! ```text
//! <config_root>/profiles/
//!     state.toml            last used profile
//!     <name>/settings.toml  Settings
//!     <name>/layout.json    dock layout, owned by the frontend
//! ```

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{
    fsutil::{read_optional, write_atomic},
    settings::Settings,
};

pub const DEFAULT_PROFILE: &str = "default";
const STATE_FILE: &str = "state.toml";
const SETTINGS_FILE: &str = "settings.toml";
const LAYOUT_FILE: &str = "layout.json";
const MAX_NAME_LEN: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("invalid profile name {0:?}: use 1-64 letters, digits, spaces, '-' or '_'")]
    InvalidName(String),
    #[error("profile {0:?} does not exist")]
    NotFound(String),
    #[error("profile {0:?} already exists")]
    AlreadyExists(String),
    #[error("cannot delete the active profile {0:?}")]
    DeleteActive(String),
    #[error("could not read {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, ProfileError>;

/// A summary of one profile, for the profile picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileInfo {
    pub name: String,
    /// Seconds since the Unix epoch the profile's settings were last written.
    pub modified: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreState {
    last_used: Option<String>,
}

/// All profiles under one directory.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    pub fn new(profiles_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: profiles_dir.into(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn validate_name(name: &str) -> Result<()> {
        let ok = !name.is_empty()
            && name.chars().count() <= MAX_NAME_LEN
            && name.trim() == name
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
        if ok {
            Ok(())
        } else {
            Err(ProfileError::InvalidName(name.to_owned()))
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn exists(&self, name: &str) -> bool {
        Self::validate_name(name).is_ok() && self.dir(name).is_dir()
    }

    /// All profiles, most recently modified first.
    pub fn list(&self) -> Result<Vec<ProfileInfo>> {
        let entries = match fs::read_dir(&self.root) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if Self::validate_name(&name).is_err() {
                continue;
            }
            let modified = fs::metadata(entry.path().join(SETTINGS_FILE))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            out.push(ProfileInfo { name, modified });
        }
        out.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    /// Creates an empty profile with default settings, or a copy of
    /// `fork_from`'s settings and layout.
    pub fn create(&self, name: &str, fork_from: Option<&str>) -> Result<Profile> {
        Self::validate_name(name)?;
        if self.exists(name) {
            return Err(ProfileError::AlreadyExists(name.to_owned()));
        }
        let source = match fork_from {
            Some(src) => Some(self.open(src)?),
            None => None,
        };
        fs::create_dir_all(self.dir(name))?;
        let profile = Profile {
            name: name.to_owned(),
            dir: self.dir(name),
        };
        match source {
            Some(src) => {
                profile.save_settings(&src.load_settings()?)?;
                if let Some(layout) = src.load_layout()? {
                    profile.save_layout(&layout)?;
                }
            }
            None => profile.save_settings(&Settings::default())?,
        }
        Ok(profile)
    }

    pub fn open(&self, name: &str) -> Result<Profile> {
        Self::validate_name(name)?;
        if !self.exists(name) {
            return Err(ProfileError::NotFound(name.to_owned()));
        }
        Ok(Profile {
            name: name.to_owned(),
            dir: self.dir(name),
        })
    }

    /// Deletes a profile directory. Refuses to delete `active`.
    pub fn delete(&self, name: &str, active: &str) -> Result<()> {
        if name == active {
            return Err(ProfileError::DeleteActive(name.to_owned()));
        }
        let profile = self.open(name)?;
        fs::remove_dir_all(&profile.dir)?;
        Ok(())
    }

    /// Opens `requested`, or else the last used profile, or else `default`,
    /// creating it when it does not exist yet. Records the result as last
    /// used only when none was requested: a `--profile` launch is a one-off
    /// and must not change which profile a plain launch opens.
    pub fn open_startup(&self, requested: Option<&str>) -> Result<Profile> {
        let name = match requested {
            Some(n) => n.to_owned(),
            None => self
                .last_used()?
                .filter(|n| self.exists(n))
                .unwrap_or_else(|| DEFAULT_PROFILE.to_owned()),
        };
        let profile = if self.exists(&name) {
            self.open(&name)?
        } else {
            self.create(&name, None)?
        };
        if requested.is_none() {
            self.set_last_used(&profile.name)?;
        }
        Ok(profile)
    }

    pub fn last_used(&self) -> Result<Option<String>> {
        let path = self.root.join(STATE_FILE);
        Ok(match read_optional(&path)? {
            Some(s) => parse_toml::<StoreState>(&path, &s)?.last_used,
            None => None,
        })
    }

    pub fn set_last_used(&self, name: &str) -> Result<()> {
        let state = StoreState {
            last_used: Some(name.to_owned()),
        };
        let text = toml::to_string(&state).expect("StoreState always serializes");
        write_atomic(&self.root.join(STATE_FILE), text.as_bytes())?;
        Ok(())
    }
}

/// One opened profile.
#[derive(Debug, Clone)]
pub struct Profile {
    name: String,
    dir: PathBuf,
}

impl Profile {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Loads settings, falling back to defaults if the file is missing.
    pub fn load_settings(&self) -> Result<Settings> {
        let path = self.dir.join(SETTINGS_FILE);
        match read_optional(&path)? {
            Some(s) => parse_toml(&path, &s),
            None => Ok(Settings::default()),
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let text = toml::to_string_pretty(settings).expect("Settings always serializes");
        write_atomic(&self.dir.join(SETTINGS_FILE), text.as_bytes())?;
        Ok(())
    }

    /// The saved dock layout. Its shape belongs to the frontend, so it is
    /// stored as opaque JSON.
    pub fn load_layout(&self) -> Result<Option<serde_json::Value>> {
        let path = self.dir.join(LAYOUT_FILE);
        match read_optional(&path)? {
            Some(s) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|e| ProfileError::Parse {
                    path,
                    source: Box::new(e),
                }),
            None => Ok(None),
        }
    }

    pub fn save_layout(&self, layout: &serde_json::Value) -> Result<()> {
        let text = serde_json::to_vec_pretty(layout).expect("JSON value always serializes");
        write_atomic(&self.dir.join(LAYOUT_FILE), &text)?;
        Ok(())
    }

    /// Deletes the saved layout so the frontend falls back to its default.
    pub fn reset_layout(&self) -> Result<()> {
        match fs::remove_file(self.dir.join(LAYOUT_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

fn parse_toml<T: serde::de::DeserializeOwned>(path: &Path, text: &str) -> Result<T> {
    toml::from_str(text).map_err(|e| ProfileError::Parse {
        path: path.to_owned(),
        source: Box::new(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SavedConnection;

    fn store() -> (tempfile::TempDir, ProfileStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        (tmp, store)
    }

    #[test]
    fn startup_creates_default_and_remembers_it() {
        let (_tmp, store) = store();
        assert!(store.list().unwrap().is_empty());
        let p = store.open_startup(None).unwrap();
        assert_eq!(p.name(), DEFAULT_PROFILE);
        assert_eq!(p.load_settings().unwrap(), Settings::default());
        assert_eq!(store.last_used().unwrap().as_deref(), Some(DEFAULT_PROFILE));
    }

    #[test]
    fn startup_resumes_last_used() {
        let (_tmp, store) = store();
        store.open_startup(None).unwrap();
        store.create("main sync", None).unwrap();
        store.set_last_used("main sync").unwrap();
        assert_eq!(store.open_startup(None).unwrap().name(), "main sync");
    }

    #[test]
    fn requested_profile_is_not_remembered() {
        let (_tmp, store) = store();
        store.open_startup(None).unwrap();
        // Created when missing, but a plain launch still opens the default.
        assert_eq!(store.open_startup(Some("summer-async")).unwrap().name(), "summer-async");
        assert!(store.exists("summer-async"));
        assert_eq!(store.open_startup(None).unwrap().name(), DEFAULT_PROFILE);
    }

    #[test]
    fn settings_and_layout_round_trip() {
        let (_tmp, store) = store();
        let p = store.open_startup(None).unwrap();
        let settings = Settings {
            ui_scale: 1.25,
            streamer_mode: true,
            server: "archipelago.gg:38281".into(),
            connections: vec![SavedConnection {
                slot: "Lemur".into(),
                auto_connect: false,
                me: false,
            }],
            pack: Some(crate::PackChoice { path: "C:/packs/x.zip".into(), variant: "map".into() }),
            archipelago_dir: "D:/Games/Archipelago".into(),
            rooms: vec![crate::settings::SavedRoom {
                server: "localhost:38281".into(),
                connections: vec![SavedConnection { slot: "Mal".into(), auto_connect: true, me: true }],
            }],
            packs_by_game: [(
                "clair obscur".to_string(),
                crate::PackChoice { path: "C:/packs/co.zip".into(), variant: "standard".into() },
            )]
            .into_iter()
            .collect(),
        };
        p.save_settings(&settings).unwrap();
        assert_eq!(p.load_settings().unwrap(), settings);

        assert_eq!(p.load_layout().unwrap(), None);
        let layout = serde_json::json!({"grid": {"root": {}}, "panels": {}});
        p.save_layout(&layout).unwrap();
        assert_eq!(p.load_layout().unwrap(), Some(layout));
        p.reset_layout().unwrap();
        assert_eq!(p.load_layout().unwrap(), None);
        p.reset_layout().unwrap();
    }

    #[test]
    fn missing_settings_fields_use_defaults() {
        let (_tmp, store) = store();
        let p = store.open_startup(None).unwrap();
        fs::write(p.dir().join(SETTINGS_FILE), "streamer_mode = true\n").unwrap();
        let s = p.load_settings().unwrap();
        assert!(s.streamer_mode);
        assert_eq!(s.ui_scale, 1.0);
    }

    #[test]
    fn fork_copies_settings_and_layout() {
        let (_tmp, store) = store();
        let a = store.open_startup(None).unwrap();
        let mut s = Settings::default();
        s.server = "localhost:38281".into();
        a.save_settings(&s).unwrap();
        a.save_layout(&serde_json::json!({"x": 1})).unwrap();

        let b = store.create("copy", Some(a.name())).unwrap();
        assert_eq!(b.load_settings().unwrap(), s);
        assert_eq!(b.load_layout().unwrap(), Some(serde_json::json!({"x": 1})));
        assert!(matches!(
            store.create("copy", None),
            Err(ProfileError::AlreadyExists(_))
        ));
    }

    #[test]
    fn rejects_bad_names_and_active_delete() {
        let (_tmp, store) = store();
        for bad in ["", "..", "a/b", r"a\b", " lead", "x".repeat(65).as_str()] {
            assert!(
                matches!(store.create(bad, None), Err(ProfileError::InvalidName(_))),
                "{bad:?}"
            );
        }
        store.open_startup(None).unwrap();
        store.create("other", None).unwrap();
        assert!(matches!(
            store.delete(DEFAULT_PROFILE, DEFAULT_PROFILE),
            Err(ProfileError::DeleteActive(_))
        ));
        store.delete("other", DEFAULT_PROFILE).unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn corrupt_settings_reports_path() {
        let (_tmp, store) = store();
        let p = store.open_startup(None).unwrap();
        fs::write(p.dir().join(SETTINGS_FILE), "ui_scale = [").unwrap();
        let err = p.load_settings().unwrap_err();
        assert!(matches!(err, ProfileError::Parse { .. }));
        assert!(err.to_string().contains(SETTINGS_FILE));
    }
}
