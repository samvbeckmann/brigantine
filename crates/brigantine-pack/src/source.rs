//! Where a pack's files come from: a folder or a zip archive.
//!
//! Paths inside a pack are always `/`-separated and relative to the pack
//! root (the folder holding `manifest.json`).

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use zip::ZipArchive;

use crate::PackError;

/// Normalises a pack-relative path: `\` to `/`, no leading `./` or `/`,
/// `.` segments dropped and `..` resolved. Returns `None` for a path that
/// would leave the pack.
pub fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

pub enum PackSource {
    Dir(PathBuf),
    Zip(ZipSource),
}

pub struct ZipSource {
    path: PathBuf,
    archive: Mutex<ZipArchive<File>>,
    /// Folder inside the archive that holds `manifest.json`, with a trailing
    /// `/`, or empty when it is at the root.
    prefix: String,
    /// Pack-relative path → archive index. Also keyed by the lower-cased
    /// path, since packs written on Windows are not always consistent about
    /// case.
    index: HashMap<String, usize>,
    lower: HashMap<String, usize>,
}

impl PackSource {
    /// Opens a folder or `.zip` pack. The pack root is where `manifest.json`
    /// is; a zip may keep it inside one top-level folder.
    pub fn open(path: &Path) -> Result<Self, PackError> {
        if path.is_dir() {
            if !path.join("manifest.json").is_file() {
                return Err(PackError::NoManifest(path.to_owned()));
            }
            return Ok(PackSource::Dir(path.to_owned()));
        }
        let file = File::open(path).map_err(|e| PackError::Io(path.to_owned(), e))?;
        let mut archive =
            ZipArchive::new(file).map_err(|e| PackError::Zip(path.to_owned(), e.to_string()))?;
        let names: Vec<(usize, String)> = (0..archive.len())
            .filter_map(|i| {
                let f = archive.by_index_raw(i).ok()?;
                if f.is_dir() {
                    return None;
                }
                Some((i, f.name().replace('\\', "/")))
            })
            .collect();
        // The shallowest manifest.json decides the root.
        let prefix = names
            .iter()
            .filter(|(_, n)| n == "manifest.json" || n.ends_with("/manifest.json"))
            .map(|(_, n)| n[..n.len() - "manifest.json".len()].to_owned())
            .min_by_key(|p| p.matches('/').count())
            .ok_or_else(|| PackError::NoManifest(path.to_owned()))?;
        let mut index = HashMap::new();
        let mut lower = HashMap::new();
        for (i, name) in names {
            if let Some(rel) = name.strip_prefix(&prefix).and_then(normalize) {
                lower.entry(rel.to_lowercase()).or_insert(i);
                index.insert(rel, i);
            }
        }
        Ok(PackSource::Zip(ZipSource {
            path: path.to_owned(),
            archive: Mutex::new(archive),
            prefix,
            index,
            lower,
        }))
    }

    /// The file or folder this pack was opened from.
    pub fn origin(&self) -> &Path {
        match self {
            PackSource::Dir(p) => p,
            PackSource::Zip(z) => &z.path,
        }
    }

    pub fn exists(&self, path: &str) -> bool {
        let Some(path) = normalize(path) else { return false };
        match self {
            PackSource::Dir(root) => root.join(&path).is_file(),
            PackSource::Zip(z) => z.lookup(&path).is_some(),
        }
    }

    /// Reads a file, or `None` when the pack does not have it.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = normalize(path)?;
        match self {
            PackSource::Dir(root) => std::fs::read(root.join(&path)).ok(),
            PackSource::Zip(z) => {
                let i = z.lookup(&path)?;
                let mut archive = z.archive.lock().unwrap();
                let mut f = archive.by_index(i).ok()?;
                let mut buf = Vec::with_capacity(f.size() as usize);
                f.read_to_end(&mut buf).ok()?;
                Some(buf)
            }
        }
    }

    /// Every file under `dir` (pack-relative, recursive), sorted.
    pub fn list(&self, dir: &str) -> Vec<String> {
        let dir = normalize(dir).map(|d| format!("{d}/")).unwrap_or_default();
        let mut out: Vec<String> = match self {
            PackSource::Dir(root) => {
                let mut out = Vec::new();
                walk(root, &root.join(&dir), &mut out);
                out
            }
            PackSource::Zip(z) => z.index.keys().filter(|k| k.starts_with(&dir)).cloned().collect(),
        };
        out.sort();
        out
    }

    /// Folder inside a zip that holds the pack (for messages).
    pub fn zip_prefix(&self) -> Option<&str> {
        match self {
            PackSource::Zip(z) => Some(&z.prefix),
            PackSource::Dir(_) => None,
        }
    }
}

impl ZipSource {
    fn lookup(&self, path: &str) -> Option<usize> {
        self.index
            .get(path)
            .or_else(|| self.lower.get(&path.to_lowercase()))
            .copied()
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(root, &p, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn normalizes_paths() {
        assert_eq!(normalize("./images\\a.png").as_deref(), Some("images/a.png"));
        assert_eq!(normalize("/a/./b/../c").as_deref(), Some("a/c"));
        assert_eq!(normalize("../secret"), None);
        assert_eq!(normalize(""), None);
    }

    #[test]
    fn zip_with_a_top_level_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.zip");
        let mut w = zip::ZipWriter::new(File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("MyPack/manifest.json", opts).unwrap();
        w.write_all(b"{}").unwrap();
        w.start_file("MyPack/Images/A.png", opts).unwrap();
        w.write_all(b"png").unwrap();
        w.finish().unwrap();

        let src = PackSource::open(&path).unwrap();
        assert_eq!(src.zip_prefix(), Some("MyPack/"));
        assert_eq!(src.read("manifest.json").unwrap(), b"{}");
        // Case-insensitive fallback.
        assert_eq!(src.read("images/a.png").unwrap(), b"png");
        assert!(src.read("../x").is_none());
        assert_eq!(src.list("Images"), vec!["Images/A.png"]);
    }
}
