//! Pack data: items, maps and the location tree, parsed leniently from the
//! pack's JSON. One malformed entry produces a warning, not a failed load.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::source::normalize;

// ---------------------------------------------------------------- helpers

fn s(v: &Map<String, Value>, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn img(v: &Map<String, Value>, k: &str) -> Option<String> {
    s(v, k).and_then(|p| normalize(&p))
}

fn b(v: &Map<String, Value>, k: &str) -> Option<bool> {
    match v.get(k)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        Value::Number(n) => Some(n.as_f64() != Some(0.0)),
        _ => None,
    }
}

fn f(v: &Map<String, Value>, k: &str) -> Option<f64> {
    match v.get(k)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn i(v: &Map<String, Value>, k: &str) -> Option<i64> {
    f(v, k).map(|x| x as i64)
}

/// `"a, b,c"` → `["a", "b", "c"]`.
pub fn split_codes(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|c| !c.is_empty()).map(str::to_owned).collect()
}

fn codes(v: &Map<String, Value>, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::String(t)) => split_codes(t),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).flat_map(split_codes).collect(),
        _ => Vec::new(),
    }
}

fn rules(v: &Map<String, Value>, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(t)) => vec![Value::String(t.clone())],
        _ => Vec::new(),
    }
}

// ------------------------------------------------------------------ items

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Toggle,
    Static,
    Progressive,
    ProgressiveToggle,
    Consumable,
    CompositeToggle,
    ToggleBadged,
    /// A type this version does not know; shown as a static image.
    Unknown,
}

impl ItemKind {
    fn parse(t: &str) -> Self {
        match t {
            "toggle" => Self::Toggle,
            "static" => Self::Static,
            "progressive" => Self::Progressive,
            "progressive_toggle" => Self::ProgressiveToggle,
            "consumable" => Self::Consumable,
            "composite_toggle" => Self::CompositeToggle,
            "toggle_badged" => Self::ToggleBadged,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Stage {
    pub name: Option<String>,
    pub img: Option<String>,
    pub img_mods: Option<String>,
    pub disabled_img: Option<String>,
    pub disabled_img_mods: Option<String>,
    pub codes: Vec<String>,
    pub inherit_codes: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompositeImage {
    pub left: bool,
    pub right: bool,
    pub img: Option<String>,
    pub img_mods: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemDef {
    pub name: String,
    pub kind: ItemKind,
    pub codes: Vec<String>,
    pub img: Option<String>,
    pub img_mods: Option<String>,
    pub disabled_img: Option<String>,
    pub disabled_img_mods: Option<String>,
    pub stages: Vec<Stage>,
    pub allow_disabled: bool,
    #[serde(rename = "loop")]
    pub loops: bool,
    pub initial_stage_idx: i64,
    pub initial_active_state: bool,
    pub initial_quantity: i64,
    pub min_quantity: i64,
    pub max_quantity: i64,
    pub increment: i64,
    pub decrement: i64,
    pub overlay_background: Option<String>,
    pub overlay_font_size: Option<f64>,
    pub overlay_align: Option<String>,
    pub item_left: Option<String>,
    pub item_right: Option<String>,
    pub images: Vec<CompositeImage>,
    pub base_item: Option<String>,
}

impl ItemDef {
    pub fn parse(v: &Value) -> Result<Self, String> {
        let o = v.as_object().ok_or("item is not an object")?;
        let kind_name = s(o, "type").ok_or("item has no type")?;
        let kind = ItemKind::parse(&kind_name);
        let stages = match o.get("stages") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_object)
                .map(|st| Stage {
                    name: s(st, "name"),
                    img: img(st, "img"),
                    img_mods: s(st, "img_mods"),
                    disabled_img: img(st, "disabled_img"),
                    disabled_img_mods: s(st, "disabled_img_mods"),
                    codes: codes(st, "codes"),
                    inherit_codes: b(st, "inherit_codes").unwrap_or(true),
                })
                .collect(),
            _ => Vec::new(),
        };
        let images = match o.get("images") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_object)
                .map(|im| CompositeImage {
                    left: b(im, "left").unwrap_or(false),
                    right: b(im, "right").unwrap_or(false),
                    img: img(im, "img"),
                    img_mods: s(im, "img_mods"),
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(ItemDef {
            name: s(o, "name").unwrap_or_default(),
            kind,
            codes: codes(o, "codes"),
            img: img(o, "img"),
            img_mods: s(o, "img_mods"),
            disabled_img: img(o, "disabled_img"),
            disabled_img_mods: s(o, "disabled_img_mods"),
            stages,
            allow_disabled: b(o, "allow_disabled").unwrap_or(true),
            loops: b(o, "loop").unwrap_or(false),
            initial_stage_idx: i(o, "initial_stage_idx").unwrap_or(0),
            initial_active_state: b(o, "initial_active_state").unwrap_or(false),
            initial_quantity: i(o, "initial_quantity").unwrap_or(0),
            min_quantity: i(o, "min_quantity").unwrap_or(0),
            // Missing means no upper limit (a max below the min is unlimited).
            max_quantity: i(o, "max_quantity").unwrap_or(-1),
            increment: i(o, "increment").unwrap_or(1),
            decrement: i(o, "decrement").unwrap_or(1),
            overlay_background: s(o, "overlay_background"),
            overlay_font_size: f(o, "overlay_font_size").or_else(|| f(o, "badge_font_size")),
            overlay_align: s(o, "overlay_align"),
            item_left: s(o, "item_left"),
            item_right: s(o, "item_right"),
            images,
            base_item: s(o, "base_item"),
        })
    }

    /// Stable key for saving this item's state.
    pub fn key(&self) -> String {
        format!("{}|{}", self.name, self.codes.join(","))
    }
}

// ------------------------------------------------------------------- maps

#[derive(Debug, Clone, Serialize)]
pub struct MapDef {
    pub name: String,
    pub img: Option<String>,
    pub location_size: f64,
    pub location_border_thickness: f64,
    pub location_shape: String,
    pub location_orientation: Option<String>,
}

impl MapDef {
    pub fn parse(v: &Value) -> Result<Self, String> {
        let o = v.as_object().ok_or("map is not an object")?;
        Ok(MapDef {
            name: s(o, "name").ok_or("map has no name")?,
            img: img(o, "img"),
            location_size: f(o, "location_size").unwrap_or(16.0),
            location_border_thickness: f(o, "location_border_thickness").unwrap_or(1.0),
            location_shape: s(o, "location_shape").unwrap_or_else(|| "rect".into()),
            location_orientation: s(o, "location_orientation"),
        })
    }
}

// -------------------------------------------------------------- locations

#[derive(Debug, Clone, Serialize)]
pub struct MapLocation {
    pub map: String,
    pub x: f64,
    pub y: f64,
    pub size: Option<f64>,
    pub border_thickness: Option<f64>,
    pub shape: Option<String>,
    #[serde(skip)]
    pub restrict_visibility_rules: Vec<Value>,
    #[serde(skip)]
    pub force_invisibility_rules: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocationDef {
    /// Full path: ancestor names and this name joined by `/`.
    pub id: String,
    pub name: String,
    pub parent: Option<usize>,
    pub map_locations: Vec<MapLocation>,
    /// Indexes into [`Locations::sections`].
    pub sections: Vec<usize>,
    #[serde(skip)]
    pub chest_unopened_img: Option<String>,
    #[serde(skip)]
    pub chest_opened_img: Option<String>,
    #[serde(skip)]
    pub access_rules: Vec<Value>,
    #[serde(skip)]
    pub visibility_rules: Vec<Value>,
    #[serde(skip)]
    parent_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SectionDef {
    /// `<location id>/<section name>`.
    pub id: String,
    pub name: String,
    pub location: usize,
    pub item_count: i64,
    pub hosted_item: Vec<String>,
    pub clear_as_group: bool,
    /// Chest images, inherited from the location and its ancestors.
    pub chest_unopened_img: Option<String>,
    pub chest_opened_img: Option<String>,
    /// For a `ref` section: the section it shows. Its state is that
    /// section's state.
    pub ref_to: Option<usize>,
    #[serde(skip)]
    pub ref_path: Option<String>,
    #[serde(skip)]
    pub access_rules: Vec<Value>,
    #[serde(skip)]
    pub visibility_rules: Vec<Value>,
}

impl SectionDef {
    pub fn is_ref(&self) -> bool {
        self.ref_path.is_some()
    }
}

/// A pin on a map: one map location of one location.
#[derive(Debug, Clone, Serialize)]
pub struct Pin {
    pub location: usize,
    pub map: String,
    pub x: f64,
    pub y: f64,
    pub size: Option<f64>,
    pub border_thickness: Option<f64>,
    pub shape: Option<String>,
    /// The location's own sections, those whose refs resolve.
    pub own: Vec<usize>,
    /// The same sections with refs resolved to the section that holds the
    /// state.
    pub sections: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct Locations {
    pub locations: Vec<LocationDef>,
    pub sections: Vec<SectionDef>,
    /// Path suffix → indexes, for `@Location/Section` lookups.
    location_index: HashMap<String, Vec<usize>>,
    section_index: HashMap<String, Vec<usize>>,
}

impl Locations {
    /// Adds the locations of one `locations.json` file.
    pub fn add_file(&mut self, root: &Value, file: &str, warnings: &mut Vec<String>) {
        let Some(list) = root.as_array() else {
            warnings.push(format!("{file}: expected an array of locations"));
            return;
        };
        for v in list {
            self.add(v, None, file, warnings);
        }
    }

    fn add(&mut self, v: &Value, parent: Option<usize>, file: &str, warnings: &mut Vec<String>) {
        let Some(o) = v.as_object() else {
            warnings.push(format!("{file}: location is not an object"));
            return;
        };
        let name = s(o, "name").unwrap_or_default();
        let index = self.locations.len();
        let map_locations = match o.get("map_locations") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_object)
                .filter_map(|m| {
                    Some(MapLocation {
                        map: s(m, "map")?,
                        x: f(m, "x").unwrap_or(0.0),
                        y: f(m, "y").unwrap_or(0.0),
                        size: f(m, "size"),
                        border_thickness: f(m, "border_thickness"),
                        shape: s(m, "shape"),
                        restrict_visibility_rules: rules(m, "restrict_visibility_rules"),
                        force_invisibility_rules: rules(m, "force_invisibility_rules"),
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        self.locations.push(LocationDef {
            id: String::new(),
            name,
            parent,
            map_locations,
            sections: Vec::new(),
            chest_unopened_img: img(o, "chest_unopened_img"),
            chest_opened_img: img(o, "chest_opened_img"),
            access_rules: rules(o, "access_rules"),
            visibility_rules: rules(o, "visibility_rules"),
            parent_ref: if parent.is_none() { s(o, "parent") } else { None },
        });
        if let Some(Value::Array(secs)) = o.get("sections") {
            for sv in secs {
                let Some(so) = sv.as_object() else { continue };
                let hosted = codes(so, "hosted_item");
                let idx = self.sections.len();
                self.sections.push(SectionDef {
                    id: String::new(),
                    name: s(so, "name").unwrap_or_default(),
                    location: index,
                    item_count: i(so, "item_count").unwrap_or(if hosted.is_empty() { 1 } else { 0 }).max(0),
                    hosted_item: hosted,
                    clear_as_group: b(so, "clear_as_group").unwrap_or(false),
                    chest_unopened_img: img(so, "chest_unopened_img"),
                    chest_opened_img: img(so, "chest_opened_img"),
                    ref_to: None,
                    ref_path: s(so, "ref"),
                    access_rules: rules(so, "access_rules"),
                    visibility_rules: rules(so, "visibility_rules"),
                });
                self.locations[index].sections.push(idx);
            }
        }
        if let Some(Value::Array(children)) = o.get("children") {
            for c in children {
                self.add(c, Some(index), file, warnings);
            }
        }
    }

    /// Computes ids, resolves `parent` overrides and `ref` sections, and
    /// fills in inherited chest images. Call once after all files are added.
    pub fn finish(&mut self, warnings: &mut Vec<String>) {
        // `parent` overrides may point at locations whose own id depends on
        // another override, so resolve in passes until nothing changes.
        let mut pending: Vec<usize> =
            (0..self.locations.len()).filter(|&i| self.locations[i].parent_ref.is_some()).collect();
        loop {
            self.compute_ids();
            let lookup = suffix_index(self.locations.iter().map(|l| l.id.as_str()));
            let before = pending.len();
            pending.retain(|&i| {
                let r = self.locations[i].parent_ref.clone().unwrap_or_default();
                let key = r.trim_start_matches('@');
                match lookup.get(key).and_then(|v| v.iter().find(|&&p| p != i && !self.is_ancestor(i, p))) {
                    Some(&p) => {
                        self.locations[i].parent = Some(p);
                        self.locations[i].parent_ref = None;
                        false
                    }
                    None => true,
                }
            });
            if pending.is_empty() || pending.len() == before {
                break;
            }
        }
        for &i in &pending {
            let l = &self.locations[i];
            warnings.push(format!("location \"{}\": parent \"{}\" not found", l.name, l.parent_ref.as_deref().unwrap_or("")));
        }
        self.compute_ids();

        // Section ids and inherited chest images.
        for si in 0..self.sections.len() {
            let loc = self.sections[si].location;
            self.sections[si].id = format!("{}/{}", self.locations[loc].id, self.sections[si].name);
            let mut l = Some(loc);
            while let Some(li) = l {
                let ld = &self.locations[li];
                let sec = &mut self.sections[si];
                if sec.chest_unopened_img.is_none() {
                    sec.chest_unopened_img = ld.chest_unopened_img.clone();
                }
                if sec.chest_opened_img.is_none() {
                    sec.chest_opened_img = ld.chest_opened_img.clone();
                }
                l = ld.parent;
            }
        }

        self.location_index = suffix_index(self.locations.iter().map(|l| l.id.as_str()));
        self.section_index = suffix_index(self.sections.iter().map(|s| s.id.as_str()));

        // Refs, following chains of refs to the section holding the state.
        let lookup = &self.section_index;
        let direct: Vec<Option<usize>> = self
            .sections
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let r = s.ref_path.as_deref()?;
                let found = lookup.get(r.trim_start_matches('@')).and_then(|v| v.iter().copied().find(|&t| t != i));
                if found.is_none() {
                    warnings.push(format!("section \"{}\": ref \"{r}\" not found", s.id));
                }
                found
            })
            .collect();
        for i in 0..self.sections.len() {
            let mut target = direct[i];
            let mut hops = 0;
            while let Some(t) = target {
                if direct[t].is_none() || hops > 16 {
                    break;
                }
                target = direct[t];
                hops += 1;
            }
            self.sections[i].ref_to = target;
        }
    }

    fn is_ancestor(&self, of: usize, candidate: usize) -> bool {
        let mut p = self.locations[candidate].parent;
        let mut hops = 0;
        while let Some(x) = p {
            if x == of {
                return true;
            }
            p = self.locations[x].parent;
            hops += 1;
            if hops > 256 {
                return true;
            }
        }
        false
    }

    fn compute_ids(&mut self) {
        for i in 0..self.locations.len() {
            let mut names = vec![self.locations[i].name.clone()];
            let mut p = self.locations[i].parent;
            let mut hops = 0;
            while let Some(x) = p {
                names.push(self.locations[x].name.clone());
                p = self.locations[x].parent;
                hops += 1;
                if hops > 256 {
                    break;
                }
            }
            names.reverse();
            self.locations[i].id = names.join("/");
        }
    }

    /// A section by full id or a `/`-boundary suffix of it (a leading `@`
    /// is ignored).
    pub fn find_section(&self, path: &str) -> Option<usize> {
        self.section_index.get(path.trim_start_matches('@')).and_then(|v| v.first().copied())
    }

    pub fn find_location(&self, path: &str) -> Option<usize> {
        self.location_index.get(path.trim_start_matches('@')).and_then(|v| v.first().copied())
    }

    /// The location and its ancestors, nearest first.
    pub fn chain(&self, location: usize) -> Vec<usize> {
        let mut out = vec![location];
        let mut p = self.locations[location].parent;
        while let Some(x) = p {
            if out.contains(&x) || out.len() > 256 {
                break;
            }
            out.push(x);
            p = self.locations[x].parent;
        }
        out
    }

    /// The section that holds `section`'s state (itself unless it is a ref).
    pub fn target(&self, section: usize) -> Option<usize> {
        let s = &self.sections[section];
        if s.is_ref() { s.ref_to } else { Some(section) }
    }

    pub fn pins(&self) -> Vec<Pin> {
        let mut out = Vec::new();
        for (li, l) in self.locations.iter().enumerate() {
            if l.map_locations.is_empty() {
                continue;
            }
            let (own, sections): (Vec<usize>, Vec<usize>) =
                l.sections.iter().filter_map(|&s| self.target(s).map(|t| (s, t))).unzip();
            for m in &l.map_locations {
                out.push(Pin {
                    location: li,
                    map: m.map.clone(),
                    x: m.x,
                    y: m.y,
                    size: m.size,
                    border_thickness: m.border_thickness,
                    shape: m.shape.clone(),
                    own: own.clone(),
                    sections: sections.clone(),
                });
            }
        }
        out
    }
}

/// Maps every `/`-boundary suffix of each id to the indexes having it, so
/// `"B/C"` finds `"A/B/C"`. Exact matches come first in each list.
fn suffix_index<'a>(ids: impl Iterator<Item = &'a str>) -> HashMap<String, Vec<usize>> {
    let mut exact: HashMap<String, Vec<usize>> = HashMap::new();
    let mut partial: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, id) in ids.enumerate() {
        exact.entry(id.to_owned()).or_default().push(i);
        let mut rest = id;
        while let Some(pos) = rest.find('/') {
            rest = &rest[pos + 1..];
            partial.entry(rest.to_owned()).or_default().push(i);
        }
    }
    for (k, v) in partial {
        exact.entry(k).or_default().extend(v);
    }
    exact
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn location_tree_refs_and_parents() {
        let mut locs = Locations::default();
        let mut w = Vec::new();
        locs.add_file(
            &json!([{
                "name": "World",
                "chest_opened_img": "images/open.png",
                "children": [{
                    "name": "Cave",
                    "map_locations": [{"map": "Overworld", "x": 10, "y": "20"}],
                    "sections": [{"name": "Chest", "item_count": 2}, {"name": "Boss", "hosted_item": "boss1"}]
                }]
            }]),
            "a.json",
            &mut w,
        );
        locs.add_file(
            &json!([
                {"name": "Detail", "parent": "@World",
                 "map_locations": [{"map": "Cave Map", "x": 1, "y": 2}],
                 "sections": [{"ref": "Cave/Chest"}, {"ref": "World/Missing/X"}]}
            ]),
            "b.json",
            &mut w,
        );
        locs.finish(&mut w);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("World/Missing/X"));

        let ids: Vec<&str> = locs.locations.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, vec!["World", "World/Cave", "World/Detail"]);
        let chest = &locs.sections[0];
        assert_eq!(chest.id, "World/Cave/Chest");
        assert_eq!(chest.item_count, 2);
        assert_eq!(chest.chest_opened_img.as_deref(), Some("images/open.png"));
        assert_eq!(locs.sections[1].item_count, 0); // hosted item only
        assert_eq!(locs.sections[2].ref_to, Some(0));

        let pins = locs.pins();
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0].y, 20.0);
        // The detail pin shows the ref'd chest; the unresolved ref is dropped.
        assert_eq!(pins[1].sections, vec![0]);
    }

    #[test]
    fn items_parse_leniently() {
        let it = ItemDef::parse(&json!({
            "name": "Bow", "type": "progressive", "allow_disabled": "false", "loop": true,
            "stages": [{"img": "./images/bow.png", "codes": "bow, arrows"}, {"codes": "silver", "inherit_codes": false}]
        }))
        .unwrap();
        assert_eq!(it.kind, ItemKind::Progressive);
        assert!(!it.allow_disabled);
        assert!(it.loops);
        assert_eq!(it.stages[0].img.as_deref(), Some("images/bow.png"));
        assert_eq!(it.stages[0].codes, vec!["bow", "arrows"]);
        assert!(!it.stages[1].inherit_codes);
        assert!(ItemDef::parse(&json!({"name": "x"})).is_err());
    }
}
