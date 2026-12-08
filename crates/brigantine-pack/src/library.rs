//! Finding installed packs.

use std::path::{Path, PathBuf};

use crate::pack::PackInfo;
use crate::source::PackSource;

/// Folders Brigantine looks in for packs: PopTracker's usual pack folders,
/// so packs installed for PopTracker show up without copying, then
/// Brigantine's own.
pub fn default_dirs(brigantine_packs: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(PathBuf::from)) {
        out.push(home.join("PopTracker").join("packs"));
        out.push(home.join("Documents").join("PopTracker").join("packs"));
    }
    out.push(brigantine_packs.to_owned());
    out
}

/// A pack that could not be read, for showing in the pack list.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BrokenPack {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Library {
    pub packs: Vec<PackInfo>,
    pub broken: Vec<BrokenPack>,
    /// The folders that were searched.
    pub dirs: Vec<String>,
}

/// Every `.zip` and pack folder directly inside `dirs`.
pub fn scan(dirs: &[PathBuf]) -> Library {
    let mut lib = Library { dirs: dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect(), ..Default::default() };
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let is_zip = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            if !(is_zip || p.join("manifest.json").is_file()) {
                continue;
            }
            match PackSource::open(&p).and_then(|s| PackInfo::read(&s)) {
                Ok(info) => lib.packs.push(info),
                Err(e) => lib.broken.push(BrokenPack { path: p.to_string_lossy().into_owned(), error: e.to_string() }),
            }
        }
    }
    lib.packs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    lib
}
