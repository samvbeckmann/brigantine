//! A loaded pack: manifest, variant, and everything its init script adds.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::model::{ItemDef, Locations, MapDef};
use crate::rules::Rules;
use crate::scan::{self, LoadKind};
use crate::source::{PackSource, normalize};
use crate::{PackError, jsonc};

#[derive(Debug, Clone, Serialize)]
pub struct VariantInfo {
    pub uid: String,
    pub display_name: String,
    pub flags: Vec<String>,
}

/// What `manifest.json` says about a pack.
#[derive(Debug, Clone, Serialize)]
pub struct PackInfo {
    /// The zip file or folder.
    pub path: String,
    pub uid: String,
    pub name: String,
    pub version: String,
    pub game_name: String,
    pub author: String,
    pub variants: Vec<VariantInfo>,
}

impl PackInfo {
    pub fn read(source: &PackSource) -> Result<Self, PackError> {
        let origin = source.origin().to_owned();
        let bytes = source.read("manifest.json").ok_or_else(|| PackError::NoManifest(origin.clone()))?;
        let v = jsonc::parse(&bytes).map_err(|e| PackError::Json(format!("{}: manifest.json", origin.display()), e.to_string()))?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let mut variants: Vec<VariantInfo> = match v.get("variants") {
            Some(Value::Object(m)) => m
                .iter()
                .map(|(uid, vv)| VariantInfo {
                    uid: uid.clone(),
                    display_name: vv
                        .get("display_name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| uid.clone()),
                    flags: vv
                        .get("flags")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                        .unwrap_or_default(),
                })
                .collect(),
            _ => Vec::new(),
        };
        if variants.is_empty() {
            variants.push(VariantInfo { uid: String::new(), display_name: "Default".into(), flags: Vec::new() });
        }
        let name = text("name");
        Ok(PackInfo {
            path: origin.to_string_lossy().into_owned(),
            uid: Some(text("package_uid")).filter(|s| !s.is_empty()).unwrap_or_else(|| name.clone()),
            name,
            version: text("package_version"),
            game_name: text("game_name"),
            author: text("author"),
            variants,
        })
    }
}

pub struct Pack {
    pub source: Arc<PackSource>,
    pub info: PackInfo,
    pub variant: String,
    pub items: Vec<ItemDef>,
    pub maps: Vec<MapDef>,
    pub locations: Locations,
    pub layouts: Map<String, Value>,
    pub classes: Map<String, Value>,
    pub settings: Value,
    /// Problems found while loading. The pack is still usable.
    pub warnings: Vec<String>,
    location_warnings: Vec<String>,
    item_by_code: HashMap<String, usize>,
    locations_dirty: bool,
    /// Parsed rules, by section, location and pin (same order as
    /// [`Locations::pins`]).
    pub section_access: Vec<Arc<Rules>>,
    pub section_visibility: Vec<Arc<Rules>>,
    pub location_access: Vec<Arc<Rules>>,
    pub location_visibility: Vec<Arc<Rules>>,
    pub pin_restrict: Vec<Arc<Rules>>,
    pub pin_force_hide: Vec<Arc<Rules>>,
}

/// Reads pack files with variant overrides, from any thread.
#[derive(Clone)]
pub struct PackFiles {
    source: Arc<PackSource>,
    variant: String,
}

impl PackFiles {
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = normalize(path)?;
        if !self.variant.is_empty() {
            let v = format!("{}/{path}", self.variant);
            if self.source.exists(&v) {
                return self.source.read(&v);
            }
        }
        self.source.read(&path)
    }
}

impl Pack {
    /// Opens a pack's manifest and picks `variant` (the first variant when
    /// empty or unknown) without loading any data files.
    pub fn open_empty(path: &Path, variant: &str) -> Result<Self, PackError> {
        let source = PackSource::open(path)?;
        let info = PackInfo::read(&source)?;
        let variant = info
            .variants
            .iter()
            .find(|v| v.uid == variant)
            .unwrap_or(&info.variants[0])
            .uid
            .clone();
        let mut pack = Pack {
            source: Arc::new(source),
            info,
            variant,
            items: Vec::new(),
            maps: Vec::new(),
            locations: Locations::default(),
            layouts: Map::new(),
            classes: Map::new(),
            settings: Value::Null,
            warnings: Vec::new(),
            location_warnings: Vec::new(),
            item_by_code: HashMap::new(),
            locations_dirty: false,
            section_access: Vec::new(),
            section_visibility: Vec::new(),
            location_access: Vec::new(),
            location_visibility: Vec::new(),
            pin_restrict: Vec::new(),
            pin_force_hide: Vec::new(),
        };
        if pack.resolve("settings.json").is_some() {
            pack.settings = pack.json("settings.json").unwrap_or(Value::Null);
        }
        Ok(pack)
    }

    /// Opens a pack and loads its data files found by reading (not running)
    /// its scripts. The Lua runtime loads packs by running them instead.
    pub fn open(path: &Path, variant: &str) -> Result<Self, PackError> {
        let mut pack = Self::open_empty(path, variant)?;
        let plan = scan::plan(&|p| pack.read(p).map(|b| String::from_utf8_lossy(&b).into_owned()));
        pack.warnings.extend(plan.warnings);
        let mut calls = plan.calls;
        if !calls.iter().any(|c| matches!(c.kind, LoadKind::Items | LoadKind::Locations | LoadKind::Layouts)) {
            pack.load_conventional(&mut calls);
        }
        for call in calls {
            pack.add_file(call.kind, &call.path);
        }
        pack.finish();
        Ok(pack)
    }

    /// When nothing says what to load: every JSON file in the usual folders.
    pub fn load_conventional(&mut self, calls: &mut Vec<scan::LoadCall>) {
        self.warnings.push("no data files found from scripts/init.lua; loading the conventional folders".into());
        for (dir, kind) in [
            ("items", LoadKind::Items),
            ("maps", LoadKind::Maps),
            ("locations", LoadKind::Locations),
            ("layouts", LoadKind::Layouts),
        ] {
            for path in self.source.list(dir) {
                if path.ends_with(".json") {
                    calls.push(scan::LoadCall { kind, path });
                }
            }
        }
    }

    /// A reader for the pack's files that can be sent to other threads.
    pub fn files(&self) -> PackFiles {
        PackFiles { source: self.source.clone(), variant: self.variant.clone() }
    }

    /// The file actually used for a pack path: the variant's copy when it
    /// has one.
    pub fn resolve(&self, path: &str) -> Option<String> {
        let path = normalize(path)?;
        if !self.variant.is_empty() {
            let v = format!("{}/{path}", self.variant);
            if self.source.exists(&v) {
                return Some(v);
            }
        }
        self.source.exists(&path).then_some(path)
    }

    /// Reads a pack file with variant overrides applied.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.source.read(&self.resolve(path)?)
    }

    fn json(&mut self, path: &str) -> Option<Value> {
        let Some(bytes) = self.read(path) else {
            self.warnings.push(format!("{path}: file not found"));
            return None;
        };
        match jsonc::parse(&bytes) {
            Ok(v) => Some(v),
            Err(e) => {
                self.warnings.push(format!("{path}: {e}"));
                None
            }
        }
    }

    /// Loads one data file (what `Tracker:AddItems` and friends do).
    /// Returns false if the file is missing or unreadable.
    pub fn add_file(&mut self, kind: LoadKind, path: &str) -> bool {
        let Some(v) = self.json(path) else { return false };
        match kind {
            LoadKind::Items => match v {
                Value::Array(list) => {
                    for (n, item) in list.iter().enumerate() {
                        match ItemDef::parse(item) {
                            Ok(it) => self.items.push(it),
                            Err(e) => self.warnings.push(format!("{path}: item {n}: {e}")),
                        }
                    }
                    self.index_items();
                }
                _ => {
                    self.warnings.push(format!("{path}: expected an array of items"));
                    return false;
                }
            },
            LoadKind::Maps => match v {
                Value::Array(list) => {
                    for (n, m) in list.iter().enumerate() {
                        match MapDef::parse(m) {
                            Ok(m) => {
                                self.maps.retain(|x| x.name != m.name);
                                self.maps.push(m);
                            }
                            Err(e) => self.warnings.push(format!("{path}: map {n}: {e}")),
                        }
                    }
                }
                _ => {
                    self.warnings.push(format!("{path}: expected an array of maps"));
                    return false;
                }
            },
            LoadKind::Locations => {
                let mut w = Vec::new();
                self.locations.add_file(&v, path, &mut w);
                self.warnings.extend(w);
                self.locations_dirty = true;
            }
            LoadKind::Layouts | LoadKind::Classes => match v {
                Value::Object(m) => {
                    let target = if kind == LoadKind::Layouts { &mut self.layouts } else { &mut self.classes };
                    target.extend(m);
                }
                _ => {
                    self.warnings.push(format!("{path}: expected an object"));
                    return false;
                }
            },
        }
        true
    }

    fn index_items(&mut self) {
        self.item_by_code.clear();
        for (i, it) in self.items.iter().enumerate() {
            for c in &it.codes {
                self.item_by_code.entry(c.clone()).or_insert(i);
            }
            for st in &it.stages {
                for c in &st.codes {
                    self.item_by_code.entry(c.clone()).or_insert(i);
                }
            }
        }
        for (i, it) in self.items.iter().enumerate() {
            self.item_by_code.entry(it.name.clone()).or_insert(i);
        }
    }

    /// Resolves ids, refs and rules for locations added since the last
    /// call. Cheap when nothing changed.
    pub fn finish(&mut self) {
        if !self.locations_dirty {
            return;
        }
        self.locations_dirty = false;
        let mut w = Vec::new();
        self.locations.finish(&mut w);
        self.location_warnings = w;
        let parse = |v: &[Value]| Arc::new(Rules::parse(v));
        self.section_access = self.locations.sections.iter().map(|s| parse(&s.access_rules)).collect();
        self.section_visibility = self.locations.sections.iter().map(|s| parse(&s.visibility_rules)).collect();
        self.location_access = self.locations.locations.iter().map(|l| parse(&l.access_rules)).collect();
        self.location_visibility = self.locations.locations.iter().map(|l| parse(&l.visibility_rules)).collect();
        let pins: Vec<(usize, usize)> = self
            .locations
            .locations
            .iter()
            .enumerate()
            .flat_map(|(li, l)| (0..l.map_locations.len()).map(move |mi| (li, mi)))
            .collect();
        self.pin_restrict = pins
            .iter()
            .map(|&(li, mi)| parse(&self.locations.locations[li].map_locations[mi].restrict_visibility_rules))
            .collect();
        self.pin_force_hide = pins
            .iter()
            .map(|&(li, mi)| parse(&self.locations.locations[li].map_locations[mi].force_invisibility_rules))
            .collect();
    }

    /// Load warnings, including unresolved references.
    pub fn all_warnings(&self) -> Vec<String> {
        self.warnings.iter().chain(&self.location_warnings).cloned().collect()
    }

    /// The item with this code (or, failing that, this name).
    pub fn find_item(&self, code: &str) -> Option<usize> {
        self.item_by_code.get(code).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn loads_a_folder_pack_with_variant_override() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let w = |p: &str, t: &str| {
            let path = root.join(p);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, t).unwrap();
        };
        w(
            "manifest.json",
            r#"{"name": "Test", "package_uid": "test", "game_name": "G",
                "variants": {"full": {"display_name": "Full", "flags": ["ap"]}, "mini": {"display_name": "Mini"}}}"#,
        );
        w(
            "scripts/init.lua",
            "Tracker:AddItems(\"items/items.json\")\nTracker:AddMaps(\"maps/maps.json\")\nTracker:AddLocations(\"locations/l.json\")\nTracker:AddLayouts(\"layouts/tracker.json\")\nTracker:AddLayouts(\"layouts/missing.json\")",
        );
        w("items/items.json", r#"[{"name": "Bow", "type": "toggle", "codes": "bow", "img": "images/bow.png"}, {"name": "broken"}]"#);
        w("maps/maps.json", r#"[{"name": "World", "img": "images/world.png"}]"#);
        w("locations/l.json", r#"[{"name": "Cave", "map_locations": [{"map": "World", "x": 1, "y": 2}], "sections": [{"name": "Chest"}]}]"#);
        w("layouts/tracker.json", r#"{"tracker_default": {"type": "itemgrid", "rows": [["bow"]]}}"#);
        w("mini/layouts/tracker.json", r#"{"tracker_default": {"type": "item", "item": "bow"}}"#);

        let full = Pack::open(root, "").unwrap();
        assert_eq!(full.variant, "full");
        assert_eq!(full.items.len(), 1);
        assert_eq!(full.find_item("bow"), Some(0));
        assert_eq!(full.find_item("Bow"), Some(0));
        assert_eq!(full.maps.len(), 1);
        assert_eq!(full.locations.pins().len(), 1);
        assert_eq!(full.layouts["tracker_default"]["type"], "itemgrid");
        assert_eq!(full.all_warnings().len(), 2, "{:?}", full.all_warnings()); // broken item, missing layout file

        let mini = Pack::open(root, "mini").unwrap();
        assert_eq!(mini.layouts["tracker_default"]["type"], "item");
        assert_eq!(mini.resolve("layouts/tracker.json").as_deref(), Some("mini/layouts/tracker.json"));
        assert_eq!(mini.resolve("items/items.json").as_deref(), Some("items/items.json"));
    }
}
