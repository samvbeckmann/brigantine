//! Finding an Archipelago install and how to start programs in it.
//!
//! Three kinds of install can run the bridge:
//! - the Windows release, with `ArchipelagoLauncher.exe`;
//! - the Linux release, with an `ArchipelagoLauncher` binary;
//! - a source checkout, with `Launcher.py`, run by a Python interpreter.

use std::path::{Path, PathBuf};

use crate::BridgeInstall;

/// The bridge apworld, built from `bridge/brigantine_bridge` by build.rs.
pub const APWORLD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/brigantine_bridge.apworld"));
pub const APWORLD_NAME: &str = "brigantine_bridge.apworld";

const WINDOWS_LAUNCHER: &str = "ArchipelagoLauncher.exe";
const LINUX_LAUNCHER: &str = "ArchipelagoLauncher";
const SOURCE_LAUNCHER: &str = "Launcher.py";

/// How to start Archipelago's launcher in one install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    /// Arguments before the component's own (the script, for a checkout).
    pub args: Vec<String>,
    /// The install folder, which the launcher runs in.
    pub dir: PathBuf,
}

impl Launch {
    /// The launcher of the install in `dir`, if it is one. `python` runs a
    /// source checkout's `Launcher.py`.
    pub fn for_install(dir: &Path, python: &str) -> Option<Self> {
        let exe = |name: &str| dir.join(name).is_file().then(|| dir.join(name));
        let (program, args) = if let Some(p) = exe(WINDOWS_LAUNCHER) {
            (p, Vec::new())
        } else if let Some(p) = exe(LINUX_LAUNCHER) {
            (p, Vec::new())
        } else if dir.join(SOURCE_LAUNCHER).is_file() {
            (PathBuf::from(python), vec![SOURCE_LAUNCHER.to_owned()])
        } else {
            return None;
        };
        Some(Self { program, args, dir: dir.to_owned() })
    }

    /// What error messages call the program.
    pub fn name(&self) -> String {
        match self.args.first() {
            Some(script) => format!("{} {script}", self.program.display()),
            None => self.program.file_name().map_or_else(|| self.program.display().to_string(), |n| n.to_string_lossy().into_owned()),
        }
    }
}

/// The Python that runs a source checkout: `BRIGANTINE_PYTHON` if set,
/// else the platform's usual name.
pub fn default_python() -> String {
    std::env::var("BRIGANTINE_PYTHON")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| if cfg!(windows) { "python".into() } else { "python3".into() })
}

/// The Archipelago folders to try: the configured one, else the usual
/// install locations.
pub fn candidate_dirs(configured: &str) -> Vec<PathBuf> {
    if !configured.trim().is_empty() {
        return vec![PathBuf::from(configured.trim())];
    }
    let mut out = Vec::new();
    if cfg!(windows) {
        out.push(PathBuf::from(r"C:\ProgramData\Archipelago"));
        for var in ["LOCALAPPDATA", "ProgramFiles", "USERPROFILE"] {
            if let Some(base) = std::env::var_os(var) {
                out.push(PathBuf::from(base).join("Archipelago"));
            }
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        out.push(PathBuf::from(home).join("Archipelago"));
    }
    out
}

/// The first candidate folder that holds an Archipelago install.
pub fn find_ap(configured: &str, python: &str) -> Option<Launch> {
    candidate_dirs(configured).into_iter().find_map(|d| Launch::for_install(&d, python))
}

/// Whether Universal Tracker is in the install: as an apworld, in a
/// release's bundled worlds, or in a checkout's worlds.
pub fn ut_installed(ap: &Path) -> bool {
    ap.join("custom_worlds").join("tracker.apworld").is_file()
        || ap.join("lib").join("worlds").join("tracker").is_dir()
        || ap.join("worlds").join("tracker").is_dir()
}

pub fn bridge_install(ap: &Path) -> BridgeInstall {
    match std::fs::read(ap.join("custom_worlds").join(APWORLD_NAME)) {
        Ok(bytes) if bytes == APWORLD => BridgeInstall::Current,
        Ok(_) => BridgeInstall::Outdated,
        Err(_) => BridgeInstall::Missing,
    }
}

/// Copies the bridge apworld into the install's custom_worlds.
pub fn install_bridge(ap: &Path) -> Result<PathBuf, String> {
    let dir = ap.join("custom_worlds");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(APWORLD_NAME);
    std::fs::write(&path, APWORLD).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_apworld_has_the_package() {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(APWORLD)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_owned()).collect();
        assert!(names.contains(&"brigantine_bridge/__init__.py".to_owned()), "{names:?}");
        assert!(names.contains(&"brigantine_bridge/bridge.py".to_owned()));
        assert!(names.contains(&"brigantine_bridge/archipelago.json".to_owned()));
    }

    #[test]
    fn configured_dir_wins() {
        assert_eq!(candidate_dirs(" D:/AP "), vec![PathBuf::from("D:/AP")]);
    }

    #[test]
    fn finds_each_kind_of_install() {
        let none = tempfile::tempdir().unwrap();
        assert_eq!(Launch::for_install(none.path(), "py"), None);

        let win = tempfile::tempdir().unwrap();
        std::fs::write(win.path().join(WINDOWS_LAUNCHER), b"").unwrap();
        let l = Launch::for_install(win.path(), "py").unwrap();
        assert_eq!((l.program, l.args), (win.path().join(WINDOWS_LAUNCHER), vec![]));

        let linux = tempfile::tempdir().unwrap();
        std::fs::write(linux.path().join(LINUX_LAUNCHER), b"").unwrap();
        assert_eq!(Launch::for_install(linux.path(), "py").unwrap().program, linux.path().join(LINUX_LAUNCHER));

        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join(SOURCE_LAUNCHER), b"").unwrap();
        let l = Launch::for_install(src.path(), "python3.12").unwrap();
        assert_eq!((l.program.clone(), l.args.clone()), (PathBuf::from("python3.12"), vec![SOURCE_LAUNCHER.to_owned()]));
        assert_eq!(l.name(), "python3.12 Launcher.py");
        assert_eq!(find_ap(&src.path().display().to_string(), "python3.12"), Some(l));
    }

    #[test]
    fn ut_in_a_checkout() {
        let src = tempfile::tempdir().unwrap();
        assert!(!ut_installed(src.path()));
        std::fs::create_dir_all(src.path().join("worlds").join("tracker")).unwrap();
        assert!(ut_installed(src.path()));
    }

    #[test]
    fn installs_and_detects_the_bridge() {
        let ap = tempfile::tempdir().unwrap();
        assert_eq!(bridge_install(ap.path()), BridgeInstall::Missing);
        install_bridge(ap.path()).unwrap();
        assert_eq!(bridge_install(ap.path()), BridgeInstall::Current);
        std::fs::write(ap.path().join("custom_worlds").join(APWORLD_NAME), b"old").unwrap();
        assert_eq!(bridge_install(ap.path()), BridgeInstall::Outdated);
    }
}
