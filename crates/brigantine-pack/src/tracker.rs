//! Tracker state for a loaded pack: what each item is set to and how many
//! checks each section has left. Changed by clicks now; by autotracking and
//! pack Lua from milestone 3.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{ItemDef, ItemKind};
use crate::pack::Pack;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ItemState {
    /// Toggles: on. Progressives with `allow_disabled`: past the off stage.
    pub active: bool,
    /// Progressive stage index into `stages`.
    pub stage: i64,
    /// Consumable count.
    pub count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
}

/// What a change touched, for the UI to apply.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Changes {
    pub items: Vec<(usize, ItemState)>,
    pub sections: Vec<(usize, i64)>,
}

impl Changes {
    fn item(&mut self, i: usize, s: ItemState) {
        self.items.retain(|(x, _)| *x != i);
        self.items.push((i, s));
    }
}

/// Saved per profile and pack, keyed by stable names so it survives pack
/// updates that reorder files.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SavedState {
    #[serde(default)]
    pub items: HashMap<String, ItemState>,
    #[serde(default)]
    pub sections: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackerState {
    pub items: Vec<ItemState>,
    /// Checks left per section. Ref sections mirror their target.
    pub sections: Vec<i64>,
}

impl TrackerState {
    pub fn new(pack: &Pack) -> Self {
        Self {
            items: pack.items.iter().map(initial).collect(),
            sections: pack.locations.sections.iter().map(|s| s.item_count).collect(),
        }
    }

    /// Adds initial state for items and sections loaded since the last call
    /// (pack scripts can load data at any time).
    pub fn grow(&mut self, pack: &Pack) {
        for def in &pack.items[self.items.len().min(pack.items.len())..] {
            self.items.push(initial(def));
        }
        for def in &pack.locations.sections[self.sections.len().min(pack.locations.sections.len())..] {
            self.sections.push(def.item_count);
        }
    }

    /// `item.Active = v` from Lua. Returns whether anything changed.
    pub fn set_active(&mut self, pack: &Pack, i: usize, on: bool) -> bool {
        let def = &pack.items[i];
        let st = &mut self.items[i];
        let before = *st;
        match def.kind {
            ItemKind::Progressive if !def.allow_disabled => {}
            ItemKind::Static | ItemKind::CompositeToggle | ItemKind::Unknown | ItemKind::Consumable => {}
            _ => st.active = on,
        }
        *st != before
    }

    /// `item.CurrentStage = n` from Lua.
    pub fn set_stage(&mut self, pack: &Pack, i: usize, n: i64) -> bool {
        let def = &pack.items[i];
        let st = &mut self.items[i];
        let before = *st;
        if matches!(def.kind, ItemKind::Progressive | ItemKind::ProgressiveToggle) && !def.stages.is_empty() {
            st.stage = n.clamp(0, def.stages.len() as i64 - 1);
        }
        *st != before
    }

    /// `item.AcquiredCount = n` from Lua.
    pub fn set_count(&mut self, pack: &Pack, i: usize, n: i64) -> bool {
        let def = &pack.items[i];
        let st = &mut self.items[i];
        let before = *st;
        if def.kind == ItemKind::Consumable {
            st.count = clamp_count(def, n);
            st.active = st.count > 0;
        }
        *st != before
    }

    pub fn saved(&self, pack: &Pack) -> SavedState {
        let mut out = SavedState::default();
        for (def, st) in pack.items.iter().zip(&self.items) {
            if *st != initial(def) {
                out.items.insert(def.key(), *st);
            }
        }
        for (def, &n) in pack.locations.sections.iter().zip(&self.sections) {
            if !def.is_ref() && n != def.item_count {
                out.sections.insert(def.id.clone(), n);
            }
        }
        out
    }

    pub fn restore(&mut self, pack: &Pack, saved: &SavedState) {
        for (i, def) in pack.items.iter().enumerate() {
            if let Some(st) = saved.items.get(&def.key()) {
                self.items[i] = *st;
            }
        }
        for (i, def) in pack.locations.sections.iter().enumerate() {
            if let Some(&n) = saved.sections.get(&def.id) {
                self.sections[i] = n.clamp(0, def.item_count);
            }
        }
        self.sync_refs(pack);
    }

    fn sync_refs(&mut self, pack: &Pack) {
        for (i, def) in pack.locations.sections.iter().enumerate() {
            if let Some(t) = def.ref_to {
                self.sections[i] = self.sections[t];
            }
        }
    }

    /// A click on an item in the item grid.
    pub fn click_item(&mut self, pack: &Pack, index: usize, button: Button) -> Changes {
        let mut ch = Changes::default();
        let Some(def) = pack.items.get(index) else { return ch };
        match def.kind {
            ItemKind::CompositeToggle => {
                // Each button flips one of the two linked items.
                let linked = match button {
                    Button::Left => def.item_left.as_deref(),
                    Button::Right => def.item_right.as_deref(),
                };
                if let Some(target) = linked.and_then(|c| pack.find_item(c)) {
                    if target != index {
                        return self.click_item(pack, target, Button::Left);
                    }
                }
                return ch;
            }
            ItemKind::ToggleBadged if button == Button::Left => {
                if let Some(base) = def.base_item.as_deref().and_then(|c| pack.find_item(c)) {
                    if base != index {
                        ch = self.click_item(pack, base, Button::Left);
                    }
                }
                // The badge's own composite displays depend on it too.
                return ch;
            }
            _ => {}
        }
        let before = self.items[index];
        let after = step(def, before, button);
        if after != before {
            self.items[index] = after;
            ch.item(index, after);
        }
        ch
    }

    /// Sets how many checks a section has left. For a ref section this
    /// changes its target, and every ref to that target follows.
    pub fn set_section(&mut self, pack: &Pack, index: usize, available: i64) -> Changes {
        let mut ch = Changes::default();
        let Some(target) = pack.locations.target(index) else { return ch };
        let def = &pack.locations.sections[target];
        let new = available.clamp(0, def.item_count);
        let old = self.sections[target];
        if new == old {
            return ch;
        }
        self.sections[target] = new;
        for (i, s) in pack.locations.sections.iter().enumerate() {
            if i == target || s.ref_to == Some(target) {
                self.sections[i] = new;
                ch.sections.push((i, new));
            }
        }
        // Hosted items are collected when their section is cleared.
        let cleared = new == 0;
        if (old == 0) != cleared {
            for code in &def.hosted_item {
                if let Some(ii) = pack.find_item(code) {
                    let mut st = self.items[ii];
                    match pack.items[ii].kind {
                        ItemKind::Consumable => st.count = (st.count + if cleared { 1 } else { -1 }).max(0),
                        _ => st.active = cleared,
                    }
                    if st != self.items[ii] {
                        self.items[ii] = st;
                        ch.item(ii, st);
                    }
                }
            }
        }
        ch
    }

    /// Hosted-item sections have no chests; they are "cleared" by toggling.
    pub fn toggle_hosted(&mut self, pack: &Pack, index: usize) -> Changes {
        let mut ch = Changes::default();
        let Some(target) = pack.locations.target(index) else { return ch };
        let def = &pack.locations.sections[target];
        let Some(first) = def.hosted_item.first().and_then(|c| pack.find_item(c)) else { return ch };
        let collect = !self.items[first].active;
        for code in &def.hosted_item {
            if let Some(ii) = pack.find_item(code) {
                let mut st = self.items[ii];
                st.active = collect;
                if st != self.items[ii] {
                    self.items[ii] = st;
                    ch.item(ii, st);
                }
            }
        }
        ch
    }

    /// How much of `code` the current items provide, PopTracker-style:
    /// 1 per active toggle or progressive stage providing it, the count for
    /// consumables.
    pub fn provider_count(&self, pack: &Pack, code: &str) -> i64 {
        let mut total = 0;
        for (def, st) in pack.items.iter().zip(&self.items) {
            total += match def.kind {
                ItemKind::Toggle | ItemKind::ToggleBadged | ItemKind::ProgressiveToggle
                    if def.stages.is_empty() =>
                {
                    (st.active && def.codes.iter().any(|c| c == code)) as i64
                }
                ItemKind::Static => def.codes.iter().any(|c| c == code) as i64,
                ItemKind::Consumable => {
                    if def.codes.iter().any(|c| c == code) { st.count } else { 0 }
                }
                ItemKind::Progressive | ItemKind::ProgressiveToggle => {
                    if !st.active || def.stages.is_empty() {
                        0
                    } else {
                        let cur = st.stage.clamp(0, def.stages.len() as i64 - 1) as usize;
                        let mut has = false;
                        for k in (0..=cur).rev() {
                            if def.stages[k].codes.iter().any(|c| c == code) {
                                has = true;
                                break;
                            }
                            if !def.stages[k].inherit_codes {
                                break;
                            }
                        }
                        (has || def.codes.iter().any(|c| c == code)) as i64
                    }
                }
                _ => 0,
            };
        }
        total
    }
}

pub(crate) fn initial(def: &ItemDef) -> ItemState {
    let n = def.stages.len() as i64;
    match def.kind {
        ItemKind::Static => ItemState { active: true, ..Default::default() },
        ItemKind::Progressive => {
            // Position 0 is the automatic "off" stage when allowed.
            let pos = def.initial_stage_idx.max(0);
            if def.allow_disabled {
                ItemState { active: pos > 0, stage: (pos - 1).clamp(0, (n - 1).max(0)), count: 0 }
            } else {
                ItemState { active: true, stage: pos.clamp(0, (n - 1).max(0)), count: 0 }
            }
        }
        ItemKind::ProgressiveToggle => ItemState {
            active: def.initial_active_state,
            stage: def.initial_stage_idx.clamp(0, (n - 1).max(0)),
            count: 0,
        },
        ItemKind::Consumable => {
            let count = clamp_count(def, def.initial_quantity);
            ItemState { active: count > 0, stage: 0, count }
        }
        _ => ItemState { active: def.initial_active_state, ..Default::default() },
    }
}

fn clamp_count(def: &ItemDef, n: i64) -> i64 {
    let n = n.max(def.min_quantity);
    if def.max_quantity >= def.min_quantity { n.min(def.max_quantity) } else { n }
}

/// The state after one click.
fn step(def: &ItemDef, st: ItemState, button: Button) -> ItemState {
    let n = def.stages.len() as i64;
    match def.kind {
        ItemKind::Toggle | ItemKind::ToggleBadged => ItemState { active: !st.active, ..st },
        ItemKind::Progressive if n > 0 => {
            // Walk positions 0..=n (0 = off) or 0..n.
            let (pos, last) = if def.allow_disabled {
                (if st.active { st.stage + 1 } else { 0 }, n)
            } else {
                (st.stage, n - 1)
            };
            let next = match button {
                Button::Left if pos < last => pos + 1,
                Button::Left if def.loops => 0,
                Button::Right if pos > 0 => pos - 1,
                Button::Right if def.loops => last,
                _ => pos,
            };
            if def.allow_disabled {
                ItemState { active: next > 0, stage: (next - 1).max(0), ..st }
            } else {
                ItemState { active: true, stage: next, ..st }
            }
        }
        ItemKind::Progressive => ItemState { active: !st.active, ..st },
        ItemKind::ProgressiveToggle => match button {
            Button::Right => ItemState { active: !st.active, ..st },
            Button::Left if n > 1 => {
                let next = if st.stage + 1 < n { st.stage + 1 } else { 0 };
                ItemState { stage: next, active: true, ..st }
            }
            Button::Left => ItemState { active: !st.active, ..st },
        },
        ItemKind::Consumable => {
            let count = match button {
                Button::Left => st.count + def.increment,
                Button::Right => st.count - def.decrement,
            };
            let count = clamp_count(def, count);
            ItemState { count, active: count > 0, ..st }
        }
        ItemKind::Static | ItemKind::CompositeToggle | ItemKind::Unknown => st,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ItemDef;
    use serde_json::json;

    fn item(v: serde_json::Value) -> ItemDef {
        ItemDef::parse(&v).unwrap()
    }

    #[test]
    fn progressive_with_off_stage() {
        let d = item(json!({"name": "Sword", "type": "progressive",
            "stages": [{"codes": "sword1"}, {"codes": "sword2"}]}));
        let mut st = initial(&d);
        assert!(!st.active);
        st = step(&d, st, Button::Left);
        assert_eq!((st.active, st.stage), (true, 0));
        st = step(&d, st, Button::Left);
        assert_eq!((st.active, st.stage), (true, 1));
        // No loop: stays on the last stage.
        st = step(&d, st, Button::Left);
        assert_eq!((st.active, st.stage), (true, 1));
        st = step(&d, step(&d, st, Button::Right), Button::Right);
        assert!(!st.active);
    }

    #[test]
    fn looping_progressive_without_off_stage() {
        let d = item(json!({"name": "Mode", "type": "progressive", "allow_disabled": false, "loop": true,
            "stages": [{"codes": "a"}, {"codes": "b"}]}));
        let st = initial(&d);
        assert_eq!((st.active, st.stage), (true, 0));
        assert_eq!(step(&d, st, Button::Right).stage, 1);
        assert_eq!(step(&d, step(&d, st, Button::Left), Button::Left).stage, 0);
    }

    #[test]
    fn consumable_clamps() {
        let d = item(json!({"name": "Key", "type": "consumable", "max_quantity": 3, "increment": 2}));
        let mut st = initial(&d);
        st = step(&d, st, Button::Left);
        assert_eq!(st.count, 2);
        st = step(&d, st, Button::Left);
        assert_eq!(st.count, 3);
        st = step(&d, step(&d, step(&d, st, Button::Right), Button::Right), Button::Right);
        assert_eq!((st.count, st.active), (0, false));
        // No max: unlimited.
        let d = item(json!({"name": "Rupee", "type": "consumable"}));
        assert_eq!(step(&d, ItemState { count: 1000, ..Default::default() }, Button::Left).count, 1001);
    }
}
