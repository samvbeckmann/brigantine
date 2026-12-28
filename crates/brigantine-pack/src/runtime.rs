//! Running a pack: its Lua scripts against Brigantine's implementation of
//! the PopTracker scripting API, and the logic pass that turns access rules
//! into pin colors.
//!
//! Written from PopTracker's published API documentation and type
//! definitions. Everything runs on one thread: the runtime is not `Send`,
//! and callers keep it on a dedicated thread.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{
    ChunkMode, Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, MetaMethod, RegistryKey, SerializeOptions, StdLib,
    Table, UserData, UserDataMethods, Value as LuaValue, Variadic, VmState,
};
use serde::Serialize;
use serde_json::Value;

use crate::model::ItemKind;
use crate::pack::Pack;
use crate::rules::{Atom, CallResult, Resolver, Rules, Wrap, combine, eval_atom, fold_term, level};
use crate::scan::LoadKind;
use crate::tracker::{Button, SavedState, TrackerState};
use crate::{PackError, scan};

/// The PopTracker version packs are told they run on.
pub const POP_VERSION: &str = "0.36.0";
const LOG_LIMIT: usize = 2000;

/// How long a pack's scripts can take over one thing (loading, an item
/// coming in, a click) before they are stopped.
const TIME_LIMIT: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(20) };
/// The same once they have been stopped, so a script stuck in a loop does
/// not hold up everything that follows for as long again.
const TIME_LIMIT_AFTER: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(2) };

/// Keeps the scripts' time.
#[derive(Default)]
struct Clock {
    /// Nested uses of the runtime count as one.
    depth: Cell<u32>,
    deadline: Cell<Option<Instant>>,
    ran_out: Cell<bool>,
}

/// Runs the clock until dropped.
struct Timed(Rc<Clock>);

impl Clock {
    fn start(self: &Rc<Self>) -> Timed {
        if self.depth.replace(self.depth.get() + 1) == 0 {
            let limit = if self.ran_out.get() { TIME_LIMIT_AFTER } else { TIME_LIMIT };
            self.deadline.set(Some(Instant::now() + limit));
        }
        Timed(self.clone())
    }

    /// Stops scripts that go past the limit with an error, also in
    /// coroutines and `pcall`s.
    fn watch(self: &Rc<Self>, lua: &Lua) -> mlua::Result<()> {
        let clock = self.clone();
        lua.set_global_hook(HookTriggers::new().every_nth_instruction(100_000), move |_, _| {
            if clock.deadline.get().is_some_and(|d| Instant::now() > d) {
                clock.ran_out.set(true);
                return Err(mlua::Error::runtime("the pack's scripts took too long and were stopped"));
            }
            Ok(VmState::Continue)
        })
    }
}

impl Drop for Timed {
    fn drop(&mut self) {
        self.0.depth.set(self.0.depth.get() - 1);
        if self.0.depth.get() == 0 {
            self.0.deadline.set(None);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Handler {
    Clear,
    Item,
    Location,
    Scout,
    Bounced,
    Retrieved,
    SetReply,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApPlayer {
    pub slot: i64,
    pub alias: String,
    pub game: String,
}

/// What the pack knows about the Archipelago slot it tracks.
#[derive(Debug, Clone, Default)]
pub struct ApInfo {
    pub connected: bool,
    pub team: i64,
    pub slot: i64,
    pub players: Vec<ApPlayer>,
    pub item_names: HashMap<i64, String>,
    pub location_names: HashMap<i64, String>,
    pub checked: Vec<i64>,
    pub missing: Vec<i64>,
}

/// Requests from pack scripts to the Archipelago server.
#[derive(Debug, Clone, PartialEq)]
pub enum Outgoing {
    Get(Vec<String>),
    SetNotify(Vec<String>),
}

/// The result of a logic pass.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Levels {
    /// Per section: how reachable it is, ignoring whether it is done.
    pub sections: Vec<u8>,
    pub section_visible: Vec<bool>,
    /// Per pin (in [`crate::model::Locations::pins`] order): its color
    /// level, `CLEARED` when nothing is left.
    pub pins: Vec<u8>,
    pub pin_visible: Vec<bool>,
}

/// How a Lua-made item looks right now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LuaItemLook {
    pub name: String,
    pub img: Option<String>,
    pub img_mods: Option<String>,
    pub badge: Option<String>,
}

/// Everything that changes while tracking, sent to the UI after each change.
#[derive(Debug, Clone, Serialize)]
pub struct DynState<'a> {
    pub items: &'a [crate::ItemState],
    pub badges: &'a [Option<String>],
    pub sections: &'a [i64],
    pub highlights: &'a [i64],
    pub levels: &'a Levels,
    pub lua_items: Vec<LuaItemLook>,
    pub lua_codes: &'a HashMap<String, usize>,
}

#[derive(Default)]
struct Memo {
    section: HashMap<usize, u8>,
    location_rules: HashMap<usize, u8>,
    location: HashMap<usize, u8>,
    busy: HashSet<(u8, usize)>,
    counts: HashMap<String, i64>,
    calls: HashMap<String, CallResult>,
}

pub struct Core {
    pub pack: Pack,
    pub state: TrackerState,
    /// Overlay text set by scripts, per JSON item.
    pub badges: Vec<Option<String>>,
    /// Hint highlight per section (PopTracker's `Highlight` values).
    pub highlights: Vec<i64>,
    pub ap: ApInfo,
    pub outgoing: Vec<Outgoing>,
    /// `Tracker:UiHint` calls, e.g. `("ActivateTab", "Lumiere")`.
    pub ui_hints: Vec<(String, String)>,
    pub log: VecDeque<String>,
    pub levels: Levels,
    lua_items: Vec<RegistryKey>,
    /// Layout code → Lua item index, for codes no JSON item provides.
    pub lua_codes: HashMap<String, usize>,
    /// AP location id → sections, from the pack's `LOCATION_MAPPING`.
    ap_locations: Option<Rc<HashMap<i64, Vec<usize>>>>,
    handlers: HashMap<Handler, Vec<(String, RegistryKey)>>,
    watches: Vec<(String, String, RegistryKey)>,
    section_watchers: Vec<(String, RegistryKey)>,
    changed_items: Vec<usize>,
    changed_sections: Vec<usize>,
    firing: bool,
    memo: Option<Memo>,
    /// Set while a rule is being explained: see [`Probe`].
    probe: Option<Probe>,
    reported: HashSet<String>,
}

/// While explaining a rule: the item codes a script looked up, and counts
/// to pretend for some codes (to find how many it wants).
#[derive(Default)]
struct Probe {
    seen: Vec<String>,
    overrides: HashMap<String, i64>,
}

type Shared = Rc<RefCell<Core>>;

impl Core {
    fn sync(&mut self) {
        self.pack.finish();
        self.state.grow(&self.pack);
        self.badges.resize(self.pack.items.len(), None);
        self.highlights.resize(self.pack.locations.sections.len(), 0);
    }

    fn print(&mut self, line: String) {
        log::debug!(target: "pack", "{line}");
        if self.log.len() >= LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// Logs a script problem once per distinct message.
    fn report(&mut self, msg: String) {
        if self.reported.insert(msg.clone()) {
            log::warn!(target: "pack", "{msg}");
            self.print(format!("[error] {msg}"));
        }
    }

    fn section_changed(&mut self, i: usize) {
        self.changed_sections.push(i);
    }
}

fn shared(lua: &Lua) -> Shared {
    lua.app_data_ref::<Shared>().expect("pack runtime state").clone()
}

fn truthy(v: &LuaValue) -> bool {
    !matches!(v, LuaValue::Nil | LuaValue::Boolean(false))
}

fn number(v: &LuaValue) -> Option<f64> {
    match v {
        LuaValue::Integer(i) => Some(*i as f64),
        LuaValue::Number(n) => Some(*n),
        LuaValue::String(s) => s.to_str().ok()?.trim().parse().ok(),
        LuaValue::Boolean(b) => Some(*b as i64 as f64),
        _ => None,
    }
}

fn string(v: &LuaValue) -> Option<String> {
    match v {
        LuaValue::String(s) => s.to_str().ok().map(|s| s.to_string()),
        LuaValue::Integer(i) => Some(i.to_string()),
        LuaValue::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn to_lua(lua: &Lua, v: &Value) -> mlua::Result<LuaValue> {
    let opts = SerializeOptions::new()
        .serialize_none_to_null(false)
        .serialize_unit_to_null(false)
        .set_array_metatable(false);
    lua.to_value_with(v, opts)
}

/// Strings from a Lua string or array of strings.
fn string_list(v: &LuaValue) -> Vec<String> {
    match v {
        LuaValue::Table(t) => t.clone().sequence_values::<LuaValue>().flatten().filter_map(|x| string(&x)).collect(),
        other => string(other).into_iter().collect(),
    }
}

// ------------------------------------------------------------ objects

/// A JSON item seen from Lua (`JsonItem`).
#[derive(Clone, Copy)]
struct JsonItem(usize);

/// A location section (`LocationSection`).
#[derive(Clone, Copy)]
struct SectionObj(usize);

/// A location (`Location`).
#[derive(Clone, Copy)]
struct LocationObj(usize);

impl UserData for JsonItem {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("SetOverlay", |lua, this, text: LuaValue| {
            let core = shared(lua);
            {
                let mut c = core.borrow_mut();
                c.sync();
                let t = string(&text).filter(|s| !s.is_empty());
                if c.badges[this.0] != t {
                    c.badges[this.0] = t;
                    c.changed_items.push(this.0);
                }
            }
            Ok(())
        });
        for noop in ["SetOverlayColor", "SetOverlayBackground", "SetOverlayFontSize", "SetOverlayAlign"] {
            m.add_method(noop, |_, _, _: Variadic<LuaValue>| Ok(()));
        }
        m.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let core = shared(lua);
            let mut c = core.borrow_mut();
            c.sync();
            let def = &c.pack.items[this.0];
            let st = c.state.items[this.0];
            Ok(match key.as_str() {
                "Name" => LuaValue::String(lua.create_string(&def.name)?),
                "Type" => LuaValue::String(lua.create_string(kind_name(def.kind))?),
                "Active" => LuaValue::Boolean(match def.kind {
                    ItemKind::Static => true,
                    ItemKind::Consumable => st.count > 0,
                    ItemKind::Progressive if !def.allow_disabled => true,
                    _ => st.active,
                }),
                "CurrentStage" => LuaValue::Integer(st.stage),
                "AcquiredCount" => LuaValue::Integer(st.count),
                "MinCount" => LuaValue::Integer(def.min_quantity),
                "MaxCount" => LuaValue::Integer(def.max_quantity),
                "Increment" => LuaValue::Integer(def.increment),
                "Decrement" => LuaValue::Integer(def.decrement),
                "BadgeText" => match &c.badges[this.0] {
                    Some(t) => LuaValue::String(lua.create_string(t)?),
                    None => LuaValue::Nil,
                },
                "Owner" => LuaValue::Table(lua.create_table()?),
                "IgnoreUserInput" => LuaValue::Boolean(false),
                _ => LuaValue::Nil,
            })
        });
        m.add_meta_method(MetaMethod::NewIndex, |lua, this, (key, value): (String, LuaValue)| {
            let core = shared(lua);
            {
                let mut c = core.borrow_mut();
                c.sync();
                let Core { pack, state, .. } = &mut *c;
                let i = this.0;
                let changed = match key.as_str() {
                    "Active" => state.set_active(pack, i, truthy(&value)),
                    "CurrentStage" => number(&value).is_some_and(|n| state.set_stage(pack, i, n as i64)),
                    "AcquiredCount" => number(&value).is_some_and(|n| state.set_count(pack, i, n as i64)),
                    "MinCount" | "MaxCount" | "Increment" | "Decrement" => {
                        if let Some(n) = number(&value) {
                            let d = &mut pack.items[i];
                            let n = n as i64;
                            match key.as_str() {
                                "MinCount" => d.min_quantity = n,
                                "MaxCount" => d.max_quantity = n,
                                "Increment" => d.increment = n,
                                _ => d.decrement = n,
                            }
                        }
                        false
                    }
                    "BadgeText" => {
                        let t = string(&value).filter(|s| !s.is_empty());
                        let ch = c.badges[i] != t;
                        c.badges[i] = t;
                        ch
                    }
                    _ => false,
                };
                if changed {
                    c.changed_items.push(i);
                }
            }
            fire(lua);
            Ok(())
        });
    }
}

fn kind_name(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Toggle => "toggle",
        ItemKind::Static => "static",
        ItemKind::Progressive => "progressive",
        ItemKind::ProgressiveToggle => "progressive_toggle",
        ItemKind::Consumable => "consumable",
        ItemKind::CompositeToggle => "composite_toggle",
        ItemKind::ToggleBadged => "toggle_badged",
        ItemKind::Unknown => "unknown",
    }
}

impl UserData for SectionObj {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let core = shared(lua);
            let (target, name, id, count, left, highlight) = {
                let mut c = core.borrow_mut();
                c.sync();
                let s = &c.pack.locations.sections[this.0];
                let t = c.pack.locations.target(this.0).unwrap_or(this.0);
                let ts = &c.pack.locations.sections[t];
                (t, s.name.clone(), s.id.clone(), ts.item_count, c.state.sections[t], c.highlights[t])
            };
            Ok(match key.as_str() {
                "Name" => LuaValue::String(lua.create_string(&name)?),
                "FullID" => LuaValue::String(lua.create_string(&id)?),
                "ChestCount" => LuaValue::Integer(count),
                "AvailableChestCount" => LuaValue::Integer(left),
                "Highlight" => LuaValue::Integer(highlight),
                "AccessibilityLevel" => {
                    let l = if count > 0 && left == 0 { level::CLEARED } else { with_memo(lua, |lua| section_level(lua, target)) };
                    LuaValue::Integer(l as i64)
                }
                "Owner" => LuaValue::Table(lua.create_table()?),
                _ => LuaValue::Nil,
            })
        });
        m.add_meta_method(MetaMethod::NewIndex, |lua, this, (key, value): (String, LuaValue)| {
            let core = shared(lua);
            {
                let mut c = core.borrow_mut();
                c.sync();
                let t = c.pack.locations.target(this.0).unwrap_or(this.0);
                match key.as_str() {
                    "AvailableChestCount" => {
                        if let Some(n) = number(&value) {
                            let Core { pack, state, .. } = &mut *c;
                            let ch = state.set_section(pack, t, n as i64);
                            for (s, _) in &ch.sections {
                                c.changed_sections.push(*s);
                            }
                            for (it, _) in &ch.items {
                                c.changed_items.push(*it);
                            }
                        }
                    }
                    "Highlight" => {
                        let h = number(&value).unwrap_or(0.0) as i64;
                        if c.highlights[t] != h {
                            c.highlights[t] = h;
                            c.section_changed(t);
                        }
                    }
                    _ => {}
                }
            }
            fire(lua);
            Ok(())
        });
    }
}

impl UserData for LocationObj {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let core = shared(lua);
            let (name, id) = {
                let mut c = core.borrow_mut();
                c.sync();
                let l = &c.pack.locations.locations[this.0];
                (l.name.clone(), l.id.clone())
            };
            Ok(match key.as_str() {
                "Name" => LuaValue::String(lua.create_string(&name)?),
                "FullID" => LuaValue::String(lua.create_string(&id)?),
                "AccessibilityLevel" => LuaValue::Integer(with_memo(lua, |lua| location_level(lua, this.0)) as i64),
                "Owner" => LuaValue::Table(lua.create_table()?),
                _ => LuaValue::Nil,
            })
        });
    }
}

/// Runs watch callbacks for item and section changes, until none are left.
fn fire(lua: &Lua) {
    let core = shared(lua);
    {
        let mut c = core.borrow_mut();
        if c.firing {
            return;
        }
        c.firing = true;
    }
    for _round in 0..64 {
        let (items, sections) = {
            let mut c = core.borrow_mut();
            (std::mem::take(&mut c.changed_items), std::mem::take(&mut c.changed_sections))
        };
        if items.is_empty() && sections.is_empty() {
            break;
        }
        // Watches: (callback, code passed to it).
        let mut calls: Vec<(Function, LuaValue)> = Vec::new();
        {
            let c = core.borrow();
            for &i in &items {
                let def = &c.pack.items[i];
                let provides = |code: &str| {
                    def.codes.iter().any(|x| x == code)
                        || def.stages.iter().any(|s| s.codes.iter().any(|x| x == code))
                        || def.name == code
                };
                for (_, code, key) in &c.watches {
                    if (code == "*" || provides(code))
                        && let (Ok(f), Ok(s)) = (lua.registry_value::<Function>(key), lua.create_string(code))
                    {
                        calls.push((f, LuaValue::String(s)));
                    }
                }
            }
            for &s in &sections {
                for (_, key) in &c.section_watchers {
                    if let (Ok(f), Ok(obj)) = (lua.registry_value::<Function>(key), lua.create_userdata(SectionObj(s))) {
                        calls.push((f, LuaValue::UserData(obj)));
                    }
                }
            }
        }
        for (f, arg) in calls {
            if let Err(e) = f.call::<()>(arg) {
                core.borrow_mut().report(format!("watch callback: {e}"));
            }
        }
    }
    core.borrow_mut().firing = false;
}

// -------------------------------------------------------------- logic

/// Runs `f` with an evaluation cache, creating one if none is active.
fn with_memo<T>(lua: &Lua, f: impl FnOnce(&Lua) -> T) -> T {
    let core = shared(lua);
    let fresh = {
        let mut c = core.borrow_mut();
        if c.memo.is_none() {
            c.memo = Some(Memo::default());
            true
        } else {
            false
        }
    };
    let out = f(lua);
    if fresh {
        core.borrow_mut().memo = None;
    }
    out
}

fn memo_get(core: &Shared, f: impl FnOnce(&Memo) -> Option<u8>) -> Option<u8> {
    core.borrow().memo.as_ref().and_then(f)
}

struct LuaResolver<'a> {
    lua: &'a Lua,
}

impl Resolver for LuaResolver<'_> {
    fn count(&mut self, code: &str) -> i64 {
        provider_count(self.lua, code)
    }

    fn call(&mut self, name: &str, args: &[String]) -> CallResult {
        let core = shared(self.lua);
        let key = format!("{name}|{}", args.join("|"));
        if let Some(r) = core.borrow().memo.as_ref().and_then(|m| m.calls.get(&key).copied()) {
            return r;
        }
        let r = match lookup_function(self.lua, name) {
            Some(f) => match f.call::<LuaValue>(Variadic::from_iter(args.iter().cloned())) {
                Ok(LuaValue::Boolean(b)) => CallResult::Bool(b),
                Ok(LuaValue::Integer(i)) => CallResult::Number(i as f64),
                Ok(LuaValue::Number(n)) => CallResult::Number(n),
                Ok(LuaValue::Nil) => CallResult::Nil,
                Ok(_) => CallResult::Bool(true),
                Err(e) => {
                    core.borrow_mut().report(format!("rule ${name}: {e}"));
                    CallResult::Nil
                }
            },
            None => {
                core.borrow_mut().report(format!("rule ${name}: no such function"));
                CallResult::Nil
            }
        };
        if let Some(m) = core.borrow_mut().memo.as_mut() {
            m.calls.insert(key, r);
        }
        r
    }

    fn reference(&mut self, path: &str) -> u8 {
        let core = shared(self.lua);
        let (sec, loc) = {
            let mut c = core.borrow_mut();
            c.sync();
            let l = &c.pack.locations;
            match l.find_section(path) {
                Some(s) => (Some(l.target(s).unwrap_or(s)), None),
                None => (None, l.find_location(path)),
            }
        };
        match (sec, loc) {
            (Some(s), _) => section_level(self.lua, s),
            (_, Some(l)) => location_level(self.lua, l),
            _ => {
                core.borrow_mut().report(format!("rule @{path}: no such location or section"));
                level::NONE
            }
        }
    }
}

/// A global function, also through dotted names (`a.b.f`).
fn lookup_function(lua: &Lua, name: &str) -> Option<Function> {
    let mut parts = name.split('.');
    let mut cur: LuaValue = lua.globals().get(parts.next()?).ok()?;
    for p in parts {
        cur = match cur {
            LuaValue::Table(t) => t.get(p).ok()?,
            _ => return None,
        };
    }
    match cur {
        LuaValue::Function(f) => Some(f),
        _ => None,
    }
}

/// `Tracker:ProviderCountForCode`: JSON items plus Lua items.
fn provider_count(lua: &Lua, code: &str) -> i64 {
    let core = shared(lua);
    if let Some(p) = core.borrow_mut().probe.as_mut() {
        if !p.seen.iter().any(|s| s == code) {
            p.seen.push(code.to_owned());
        }
        if let Some(&n) = p.overrides.get(code) {
            return n;
        }
    }
    if let Some(n) = core.borrow().memo.as_ref().and_then(|m| m.counts.get(code).copied()) {
        return n;
    }
    let (mut n, items) = {
        let mut c = core.borrow_mut();
        c.sync();
        let n = c.state.provider_count(&c.pack, code);
        let items: Vec<Table> = c.lua_items.iter().filter_map(|k| lua.registry_value(k).ok()).collect();
        (n, items)
    };
    for t in items {
        if let Ok(LuaValue::Function(f)) = t.get::<LuaValue>("ProvidesCodeFunc") {
            match f.call::<LuaValue>((t.clone(), code)) {
                Ok(v) => n += number(&v).unwrap_or(0.0) as i64,
                Err(e) => core.borrow_mut().report(format!("ProvidesCodeFunc: {e}")),
            }
        }
    }
    if let Some(m) = core.borrow_mut().memo.as_mut() {
        m.counts.insert(code.to_owned(), n);
    }
    n
}

fn eval_rules(lua: &Lua, rules: &Rules) -> u8 {
    rules.eval(&mut LuaResolver { lua })
}

/// The level from a location's own rules and its ancestors'.
fn location_rules_level(lua: &Lua, li: usize) -> u8 {
    let core = shared(lua);
    if let Some(l) = memo_get(&core, |m| m.location_rules.get(&li).copied()) {
        return l;
    }
    if !core.borrow_mut().memo.as_mut().is_some_and(|m| m.busy.insert((0, li))) {
        return level::NONE;
    }
    let (rules, parent) = {
        let c = core.borrow();
        (c.pack.location_access.get(li).cloned(), c.pack.locations.locations[li].parent)
    };
    let mut l = rules.map_or(level::NORMAL, |r| eval_rules(lua, &r));
    if l > level::NONE
        && let Some(p) = parent
    {
        l = l.min(location_rules_level(lua, p));
    }
    if let Some(m) = core.borrow_mut().memo.as_mut() {
        m.busy.remove(&(0, li));
        m.location_rules.insert(li, l);
    }
    l
}

/// How reachable a section is (not counting whether it is done).
fn section_level(lua: &Lua, si: usize) -> u8 {
    let core = shared(lua);
    if let Some(l) = memo_get(&core, |m| m.section.get(&si).copied()) {
        return l;
    }
    if !core.borrow_mut().memo.as_mut().is_some_and(|m| m.busy.insert((1, si))) {
        return level::NONE;
    }
    let (rules, loc) = {
        let c = core.borrow();
        (c.pack.section_access.get(si).cloned(), c.pack.locations.sections[si].location)
    };
    let mut l = location_rules_level(lua, loc);
    if l > level::NONE
        && let Some(r) = rules
    {
        l = l.min(eval_rules(lua, &r));
    }
    if let Some(m) = core.borrow_mut().memo.as_mut() {
        m.busy.remove(&(1, si));
        m.section.insert(si, l);
    }
    l
}

/// A location's level: its sections combined, or its own rules when it
/// has none.
fn location_level(lua: &Lua, li: usize) -> u8 {
    let core = shared(lua);
    if let Some(l) = memo_get(&core, |m| m.location.get(&li).copied()) {
        return l;
    }
    let sections: Vec<usize> = {
        let c = core.borrow();
        let locs = &c.pack.locations;
        locs.locations[li].sections.iter().filter_map(|&s| locs.target(s)).collect()
    };
    let l = if sections.is_empty() {
        location_rules_level(lua, li)
    } else {
        let levels: Vec<u8> = sections.iter().map(|&s| section_level(lua, s)).collect();
        combine(levels).unwrap_or(level::NONE)
    };
    if let Some(m) = core.borrow_mut().memo.as_mut() {
        m.location.insert(li, l);
    }
    l
}

fn rules_pass(lua: &Lua, rules: &Rules) -> bool {
    rules.is_empty() || eval_rules(lua, rules) > level::NONE
}

/// The full logic pass: every section, then every pin.
fn evaluate_all(lua: &Lua) -> Levels {
    with_memo(lua, |lua| {
        let core = shared(lua);
        let (n_sections, n_locations) = {
            let mut c = core.borrow_mut();
            c.sync();
            (c.pack.locations.sections.len(), c.pack.locations.locations.len())
        };
        let mut out = Levels::default();
        // Location visibility, including ancestors.
        let mut loc_visible = vec![true; n_locations];
        for li in 0..n_locations {
            let (rules, parent) = {
                let c = core.borrow();
                (c.pack.location_visibility[li].clone(), c.pack.locations.locations[li].parent)
            };
            let own = rules_pass(lua, &rules);
            // Parents come before children in load order, so theirs is known.
            loc_visible[li] = own && parent.is_none_or(|p| p >= li || loc_visible[p]);
        }
        let mut targets = Vec::with_capacity(n_sections);
        for si in 0..n_sections {
            let (target, rules, loc) = {
                let c = core.borrow();
                let s = &c.pack.locations.sections[si];
                (c.pack.locations.target(si), c.pack.section_visibility[si].clone(), s.location)
            };
            out.sections.push(target.map_or(level::NONE, |t| section_level(lua, t)));
            out.section_visible.push(loc_visible[loc] && rules_pass(lua, &rules));
            targets.push(target);
        }
        // A section that mirrors another (`ref`) is hidden with it: when the
        // pack hides a check the seed does not have, every pin showing that
        // check drops it, not only the one the rules were written on.
        let own_visible = out.section_visible.clone();
        for (si, target) in targets.into_iter().enumerate() {
            if let Some(t) = target.filter(|&t| t != si) {
                out.section_visible[si] &= own_visible[t];
            }
        }
        let pins = core.borrow().pack.locations.pins();
        for (pi, pin) in pins.iter().enumerate() {
            let (restrict, force) = {
                let c = core.borrow();
                (c.pack.pin_restrict[pi].clone(), c.pack.pin_force_hide[pi].clone())
            };
            let mut visible = loc_visible[pin.location]
                && rules_pass(lua, &restrict)
                && (force.is_empty() || eval_rules(lua, &force) == level::NONE);
            // A pin whose sections are all hidden is hidden too.
            if !pin.own.is_empty() && !pin.own.iter().any(|o| out.section_visible[*o]) {
                visible = false;
            }
            out.pin_visible.push(visible);
        }
        out.pins = pin_levels(&core.borrow(), &pins, &out.sections, &out.section_visible);
        out
    })
}

/// Each pin's level from its sections' levels: the sections it shows (all
/// of them when every one is hidden), not done, combined; Cleared when
/// none is left.
fn pin_levels(c: &Core, pins: &[crate::Pin], sections: &[u8], visible: &[bool]) -> Vec<u8> {
    pins.iter()
        .map(|pin| {
            let mut shown: Vec<usize> =
                pin.own.iter().zip(&pin.sections).filter(|(o, _)| visible[**o]).map(|(_, t)| *t).collect();
            if shown.is_empty() {
                shown = pin.sections.clone();
            }
            combine(shown.iter().filter(|&&s| !section_done(c, s)).map(|&s| sections[s])).unwrap_or(level::CLEARED)
        })
        .collect()
}

fn section_done(c: &Core, s: usize) -> bool {
    let def = &c.pack.locations.sections[s];
    if def.item_count == 0 {
        def.hosted_item.first().and_then(|code| c.pack.find_item(code)).is_some_and(|i| c.state.items[i].active)
    } else {
        c.state.sections[s] == 0
    }
}

// ----------------------------------------------------------- the API

fn install_api(lua: &Lua, variant: &str) -> mlua::Result<()> {
    let g = lua.globals();

    // Sandbox: no file or process access beyond the pack itself.
    for name in ["io", "dofile", "loadfile"] {
        g.set(name, LuaValue::Nil)?;
    }
    if let Ok(os) = g.get::<Table>("os") {
        for name in ["execute", "exit", "remove", "rename", "tmpname", "getenv", "setlocale"] {
            os.set(name, LuaValue::Nil)?;
        }
    }
    if let Ok(pkg) = g.get::<Table>("package") {
        pkg.set("loadlib", LuaValue::Nil)?;
        pkg.set("cpath", "")?;
        pkg.set("path", "")?;
        // Lua's own loaders, which read files from anywhere.
        pkg.set("searchers", LuaValue::Nil)?;
        pkg.set("searchpath", LuaValue::Nil)?;
    }
    // Only source text: Lua does not check compiled chunks, and a crafted
    // one can break out of the interpreter.
    lua.load(
        r#"
        local load = load
        function _G.load(chunk, name, _, ...) return load(chunk, name, "t", ...) end
        "#,
    )
    .set_name("=brigantine-sandbox")
    .exec()?;

    g.set("PopVersion", POP_VERSION)?;
    g.set(
        "print",
        lua.create_function(|lua, args: Variadic<LuaValue>| {
            let line = args
                .iter()
                .map(|v| match v {
                    LuaValue::Nil => "nil".to_owned(),
                    LuaValue::Boolean(b) => b.to_string(),
                    other => string(other).unwrap_or_else(|| other.type_name().to_string()),
                })
                .collect::<Vec<_>>()
                .join("\t");
            shared(lua).borrow_mut().print(line);
            Ok(())
        })?,
    )?;

    let levels = lua.create_table()?;
    for (k, v) in [("None", 0), ("Partial", 1), ("Inspect", 3), ("SequenceBreak", 5), ("Normal", 6), ("Cleared", 7)] {
        levels.set(k, v)?;
    }
    g.set("AccessibilityLevel", levels)?;
    let highlight = lua.create_table()?;
    for (k, v) in [("Avoid", -1), ("None", 0), ("NoPriority", 1), ("Unspecified", 2), ("Priority", 3)] {
        highlight.set(k, v)?;
    }
    g.set("Highlight", highlight)?;

    // ImageReference: images are pack paths with optional mods.
    let image = lua.create_table()?;
    image.set(
        "FromPackRelativePath",
        lua.create_function(|lua, (_, path): (LuaValue, String)| {
            let t = lua.create_table()?;
            t.set("__img", path)?;
            Ok(t)
        })?,
    )?;
    image.set(
        "FromImageReference",
        lua.create_function(|lua, (_, orig, mods): (LuaValue, LuaValue, Option<String>)| {
            let t = lua.create_table()?;
            let (path, old) = image_ref(&orig);
            t.set("__img", path)?;
            let mods = [old, mods].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
            t.set("__mods", mods)?;
            Ok(t)
        })?,
    )?;
    g.set("ImageReference", image)?;

    install_tracker(lua, variant)?;
    install_script_host(lua)?;
    install_archipelago(lua)?;

    let auto = lua.create_table()?;
    auto.set(
        "GetConnectionState",
        lua.create_function(|lua, (_, name): (LuaValue, String)| {
            Ok(if name == "AP" && shared(lua).borrow().ap.connected { 3 } else { 0 })
        })?,
    )?;
    for f in ["ReadU8", "ReadU16", "ReadU24", "ReadU32"] {
        auto.set(f, lua.create_function(|_, _: Variadic<LuaValue>| Ok(0))?)?;
    }
    auto.set("ReadVariable", lua.create_function(|_, _: Variadic<LuaValue>| Ok(LuaValue::Nil))?)?;
    auto.set("SelectedConnectorType", lua.create_table()?)?;
    g.set("AutoTracker", auto)?;

    // `require` loads modules from the pack.
    g.set(
        "require",
        lua.create_function(|lua, module: String| {
            let loaded: Table = lua.globals().get::<Table>("package")?.get("loaded")?;
            if let Ok(v) = loaded.get::<LuaValue>(module.as_str())
                && !matches!(v, LuaValue::Nil)
            {
                return Ok(v);
            }
            let m = module.replace('.', "/");
            let candidates = [
                format!("scripts/{m}.lua"),
                format!("scripts/{m}/init.lua"),
                format!("{m}.lua"),
                format!("{m}/init.lua"),
            ];
            let found = {
                let core = shared(lua);
                let c = core.borrow();
                candidates.iter().find_map(|p| c.pack.read(p).map(|b| (p.clone(), b)))
            };
            let Some((path, bytes)) = found else {
                return Err(mlua::Error::runtime(format!("module '{module}' not found in the pack")));
            };
            let v: LuaValue = lua.load(&bytes[..]).set_mode(ChunkMode::Text).set_name(format!("@{path}")).call(module.as_str())?;
            let v = if matches!(v, LuaValue::Nil) { LuaValue::Boolean(true) } else { v };
            loaded.set(module.as_str(), v.clone())?;
            Ok(v)
        })?,
    )?;

    // Lua items are tables with PopTracker's LuaItem methods.
    let register = lua.create_function(|lua, t: Table| {
        let key = lua.create_registry_value(t)?;
        shared(lua).borrow_mut().lua_items.push(key);
        Ok(())
    })?;
    let make: Function = lua
        .load(
            r#"
            local register = ...
            local methods = {}
            function methods:SetOverlay(t) rawset(self, "BadgeText", t) end
            function methods:SetOverlayColor(c) rawset(self, "BadgeTextColor", c) end
            function methods:SetOverlayBackground() end
            function methods:SetOverlayFontSize() end
            function methods:SetOverlayAlign() end
            function methods:Set(k, v)
                local p = rawget(self, "__props")
                local old = p[k]
                p[k] = v
                if old ~= v and self.PropertyChangedFunc then self:PropertyChangedFunc(k, v, old) end
            end
            function methods:Get(k) return rawget(self, "__props")[k] end
            local mt = { __index = function(_, k) if k == "Type" then return "custom" end return methods[k] end }
            return function()
                local t = setmetatable({ Name = "", ItemState = {}, Owner = {}, __props = {} }, mt)
                register(t)
                return t
            end
            "#,
        )
        .set_name("=brigantine-luaitem")
        .call(register)?;
    lua.set_named_registry_value("brigantine.make_lua_item", make)?;
    Ok(())
}

/// `(path, mods)` from an ImageReference table or a plain path string.
fn image_ref(v: &LuaValue) -> (Option<String>, Option<String>) {
    match v {
        LuaValue::Table(t) => (t.get::<Option<String>>("__img").ok().flatten(), t.get::<Option<String>>("__mods").ok().flatten()),
        LuaValue::String(_) => (string(v), None),
        _ => (None, None),
    }
}

fn find_object(lua: &Lua, code: &str) -> mlua::Result<LuaValue> {
    let core = shared(lua);
    let found = {
        let mut c = core.borrow_mut();
        c.sync();
        if code.starts_with('@') {
            let l = &c.pack.locations;
            if let Some(s) = l.find_section(code) {
                Some(Ok(SectionObj(s)))
            } else {
                l.find_location(code).map(|li| Err(LocationObj(li)))
            }
        } else {
            None
        }
    };
    if let Some(obj) = found {
        return match obj {
            Ok(s) => Ok(LuaValue::UserData(lua.create_userdata(s)?)),
            Err(l) => Ok(LuaValue::UserData(lua.create_userdata(l)?)),
        };
    }
    if code.starts_with('@') {
        return Ok(LuaValue::Nil);
    }
    if let Some(i) = core.borrow().pack.find_item(code) {
        return Ok(LuaValue::UserData(lua.create_userdata(JsonItem(i))?));
    }
    let items: Vec<Table> = {
        let c = core.borrow();
        c.lua_items.iter().filter_map(|k| lua.registry_value(k).ok()).collect()
    };
    for t in items {
        if let Ok(LuaValue::Function(f)) = t.get::<LuaValue>("CanProvideCodeFunc")
            && f.call::<LuaValue>((t.clone(), code)).map(|v| truthy(&v)).unwrap_or(false)
        {
            return Ok(LuaValue::Table(t));
        }
    }
    Ok(LuaValue::Nil)
}

fn install_tracker(lua: &Lua, variant: &str) -> mlua::Result<()> {
    let t = lua.create_table()?;
    t.set("ActiveVariantUID", variant)?;
    t.set("BulkUpdate", false)?;
    t.set("AllowDeferredLogicUpdate", false)?;
    for (name, kind) in [
        ("AddItems", LoadKind::Items),
        ("AddMaps", LoadKind::Maps),
        ("AddLocations", LoadKind::Locations),
        ("AddLayouts", LoadKind::Layouts),
        ("AddClasses", LoadKind::Classes),
    ] {
        t.set(
            name,
            lua.create_function(move |lua, (_, path): (LuaValue, String)| {
                let core = shared(lua);
                let mut c = core.borrow_mut();
                let ok = c.pack.add_file(kind, &path);
                // Location data is finished lazily, on first use.
                Ok(ok)
            })?,
        )?;
    }
    t.set(
        "ProviderCountForCode",
        lua.create_function(|lua, (_, code): (LuaValue, String)| Ok(with_memo(lua, |lua| provider_count(lua, &code))))?,
    )?;
    t.set(
        "FindObjectForCode",
        lua.create_function(|lua, (_, code): (LuaValue, String)| find_object(lua, &code))?,
    )?;
    t.set(
        "UiHint",
        lua.create_function(|lua, (_, name, value): (LuaValue, String, LuaValue)| {
            shared(lua).borrow_mut().ui_hints.push((name, string(&value).unwrap_or_default()));
            Ok(())
        })?,
    )?;
    lua.globals().set("Tracker", t)
}

fn load_script(lua: &Lua, path: &str) -> bool {
    let core = shared(lua);
    let bytes = core.borrow().pack.read(path);
    let Some(bytes) = bytes else {
        core.borrow_mut().report(format!("{path}: script not found"));
        return false;
    };
    match lua.load(&bytes[..]).set_mode(ChunkMode::Text).set_name(format!("@{path}")).exec() {
        Ok(()) => true,
        Err(e) => {
            let msg = format!("{path}: {e}");
            let mut c = core.borrow_mut();
            c.pack.warnings.push(msg.clone());
            c.report(msg);
            false
        }
    }
}

fn install_script_host(lua: &Lua) -> mlua::Result<()> {
    let t = lua.create_table()?;
    t.set("LoadScript", lua.create_function(|lua, (_, path): (LuaValue, String)| Ok(load_script(lua, &path)))?)?;
    t.set(
        "CreateLuaItem",
        lua.create_function(|lua, _: LuaValue| {
            let make: Function = lua.named_registry_value("brigantine.make_lua_item")?;
            make.call::<Table>(())
        })?,
    )?;
    t.set(
        "AddWatchForCode",
        lua.create_function(|lua, (_, name, code, f): (LuaValue, String, String, Function)| {
            let key = lua.create_registry_value(f)?;
            let core = shared(lua);
            let mut c = core.borrow_mut();
            c.watches.retain(|(n, _, _)| *n != name);
            c.watches.push((name.clone(), code, key));
            Ok(name)
        })?,
    )?;
    t.set(
        "RemoveWatchForCode",
        lua.create_function(|lua, (_, name): (LuaValue, String)| {
            let core = shared(lua);
            let mut c = core.borrow_mut();
            let before = c.watches.len();
            c.watches.retain(|(n, _, _)| *n != name);
            Ok(c.watches.len() != before)
        })?,
    )?;
    t.set(
        "AddOnLocationSectionChangedHandler",
        lua.create_function(|lua, (_, name, f): (LuaValue, String, Function)| {
            let key = lua.create_registry_value(f)?;
            let core = shared(lua);
            let mut c = core.borrow_mut();
            c.section_watchers.retain(|(n, _)| *n != name);
            c.section_watchers.push((name.clone(), key));
            Ok(name)
        })?,
    )?;
    t.set(
        "RemoveOnLocationSectionChangedHandler",
        lua.create_function(|lua, (_, name): (LuaValue, String)| {
            let core = shared(lua);
            let mut c = core.borrow_mut();
            let before = c.section_watchers.len();
            c.section_watchers.retain(|(n, _)| *n != name);
            Ok(c.section_watchers.len() != before)
        })?,
    )?;
    // Memory, variable and frame hooks belong to emulator autotracking,
    // which Brigantine does not do: accept and ignore them.
    for name in [
        "AddMemoryWatch",
        "AddVariableWatch",
        "AddOnFrameHandler",
        "RemoveMemoryWatch",
        "RemoveVariableWatch",
        "RemoveOnFrameHandler",
        "AsyncProgress",
    ] {
        t.set(name, lua.create_function(|_, _: Variadic<LuaValue>| Ok(true))?)?;
    }
    // Async scripts run synchronously here, which gives the same results.
    t.set(
        "RunScriptAsync",
        lua.create_function(|lua, (_, path, arg, done, _progress): (LuaValue, String, LuaValue, Option<Function>, LuaValue)| {
            let core = shared(lua);
            let bytes = core.borrow().pack.read(&path);
            let Some(bytes) = bytes else { return Ok(false) };
            let result: LuaValue = lua.load(&bytes[..]).set_mode(ChunkMode::Text).set_name(format!("@{path}")).call(arg)?;
            if let Some(f) = done {
                f.call::<()>(result)?;
            }
            Ok(true)
        })?,
    )?;
    t.set(
        "RunStringAsync",
        lua.create_function(|lua, (_, code, arg, done, _progress): (LuaValue, String, LuaValue, Option<Function>, LuaValue)| {
            let result: LuaValue = lua.load(code).set_mode(ChunkMode::Text).set_name("=RunStringAsync").call(arg)?;
            if let Some(f) = done {
                f.call::<()>(result)?;
            }
            Ok(true)
        })?,
    )?;
    lua.globals().set("ScriptHost", t)
}

fn install_archipelago(lua: &Lua) -> mlua::Result<()> {
    let t = lua.create_table()?;
    t.set("PlayerNumber", -1)?;
    t.set("TeamNumber", -1)?;
    t.set("CheckedLocations", lua.create_table()?)?;
    t.set("MissingLocations", lua.create_table()?)?;
    let status = lua.create_table()?;
    for (k, v) in [("UNKNOWN", 0), ("CONNECTED", 5), ("READY", 10), ("PLAYING", 20), ("GOAL", 30)] {
        status.set(k, v)?;
    }
    t.set("ClientStatus", status)?;
    for (name, kind) in [
        ("AddClearHandler", Handler::Clear),
        ("AddItemHandler", Handler::Item),
        ("AddLocationHandler", Handler::Location),
        ("AddScoutHandler", Handler::Scout),
        ("AddBouncedHandler", Handler::Bounced),
        ("AddRetrievedHandler", Handler::Retrieved),
        ("AddSetReplyHandler", Handler::SetReply),
    ] {
        t.set(
            name,
            lua.create_function(move |lua, (_, name, f): (LuaValue, String, Function)| {
                let key = lua.create_registry_value(f)?;
                let core = shared(lua);
                let mut c = core.borrow_mut();
                let list = c.handlers.entry(kind).or_default();
                list.retain(|(n, _)| *n != name);
                list.push((name, key));
                Ok(true)
            })?,
        )?;
    }
    t.set(
        "Get",
        lua.create_function(|lua, (_, keys): (LuaValue, LuaValue)| {
            let keys = string_list(&keys);
            let core = shared(lua);
            let mut c = core.borrow_mut();
            if !c.ap.connected {
                return Ok(false);
            }
            if !keys.is_empty() {
                c.outgoing.push(Outgoing::Get(keys));
            }
            Ok(true)
        })?,
    )?;
    t.set(
        "SetNotify",
        lua.create_function(|lua, (_, keys): (LuaValue, LuaValue)| {
            let keys = string_list(&keys);
            let core = shared(lua);
            let mut c = core.borrow_mut();
            if !c.ap.connected {
                return Ok(false);
            }
            if !keys.is_empty() {
                c.outgoing.push(Outgoing::SetNotify(keys));
            }
            Ok(true)
        })?,
    )?;
    // Brigantine connects as a tracker: it never sends checks, scouts or
    // status changes for the player.
    for name in ["LocationChecks", "LocationScouts", "StatusUpdate"] {
        t.set(
            name,
            lua.create_function(move |lua, _: Variadic<LuaValue>| {
                shared(lua).borrow_mut().report(format!("Archipelago:{name} is not supported by Brigantine"));
                Ok(false)
            })?,
        )?;
    }
    t.set(
        "GetPlayerAlias",
        lua.create_function(|lua, (_, slot): (LuaValue, Option<i64>)| {
            let core = shared(lua);
            let c = core.borrow();
            let slot = slot.unwrap_or(c.ap.slot);
            Ok(c.ap.players.iter().find(|p| p.slot == slot).map(|p| p.alias.clone()))
        })?,
    )?;
    t.set(
        "GetPlayerGame",
        lua.create_function(|lua, (_, slot): (LuaValue, Option<i64>)| {
            let core = shared(lua);
            let c = core.borrow();
            let slot = slot.unwrap_or(c.ap.slot);
            Ok(c.ap.players.iter().find(|p| p.slot == slot).map(|p| p.game.clone()))
        })?,
    )?;
    t.set(
        "GetItemName",
        lua.create_function(|lua, (_, id, _game): (LuaValue, i64, LuaValue)| {
            Ok(shared(lua).borrow().ap.item_names.get(&id).cloned())
        })?,
    )?;
    t.set(
        "GetLocationName",
        lua.create_function(|lua, (_, id, _game): (LuaValue, i64, LuaValue)| {
            Ok(shared(lua).borrow().ap.location_names.get(&id).cloned())
        })?,
    )?;
    lua.globals().set("Archipelago", t)
}

// ------------------------------------------------------------ runtime

// ------------------------------------------------------------ explain

/// Why a section has its level under the pack's rules: every rule list
/// that applies to it (its location's ancestors', its location's, its own),
/// each alternative, and each term with what it needs.
#[derive(Debug, Clone, Serialize)]
pub struct RuleExplain {
    pub level: u8,
    /// Only the scopes that have rules, outermost first.
    pub scopes: Vec<ScopeExplain>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScopeExplain {
    pub name: String,
    /// "location" or "section".
    pub kind: &'static str,
    pub level: u8,
    pub alts: Vec<AltExplain>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AltExplain {
    pub level: u8,
    pub terms: Vec<TermExplain>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TermExplain {
    /// Readable form: an item name, a function call, a reference.
    pub text: String,
    /// "plain", "optional" (sequence break when missing) or "inspect".
    pub wrap: &'static str,
    /// The term's own level, before its wrapping is applied.
    pub level: u8,
    /// Items the term counts: an item code's own, or those a script
    /// looked up, with how many it needs when that could be worked out.
    pub items: Vec<ItemCount>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemCount {
    pub code: String,
    pub name: String,
    pub have: i64,
    pub need: Option<i64>,
}

/// The largest count tried when working out how many of an item a script
/// wants.
const PROBE_LIMIT: i64 = 1 << 16;

/// Evaluates one atom from scratch, noting item lookups and pretending the
/// given counts. Returns its level and the codes looked up.
fn probe_atom(lua: &Lua, atom: &Atom, overrides: &HashMap<String, i64>) -> (u8, Vec<String>) {
    let core = shared(lua);
    {
        let mut c = core.borrow_mut();
        c.memo = Some(Memo::default());
        c.probe = Some(Probe { seen: Vec::new(), overrides: overrides.clone() });
    }
    let l = eval_atom(atom, &mut LuaResolver { lua });
    let seen = {
        let mut c = core.borrow_mut();
        c.memo = None;
        c.probe.take().map(|p| p.seen).unwrap_or_default()
    };
    (l, seen)
}

/// The smallest count of `code` that makes `atom` pass, other things equal,
/// or `None` when no count up to [`PROBE_LIMIT`] does.
fn needed_count(lua: &Lua, atom: &Atom, code: &str, have: i64) -> Option<i64> {
    let passes = |n: i64| probe_atom(lua, atom, &HashMap::from([(code.to_owned(), n)])).0 > level::NONE;
    let mut lo = have.max(0); // known to fail
    let mut hi = (have + 1).max(1);
    while !passes(hi) {
        if hi >= PROBE_LIMIT {
            return None;
        }
        lo = hi;
        hi = (hi * 2).min(PROBE_LIMIT);
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if passes(mid) { hi = mid } else { lo = mid }
    }
    Some(hi)
}

fn item_name(c: &Core, code: &str) -> String {
    c.pack.find_item(code).map_or_else(|| code.to_owned(), |i| c.pack.items[i].name.clone())
}

fn current_count(lua: &Lua, code: &str) -> i64 {
    with_memo(lua, |lua| provider_count(lua, code))
}

fn explain_term(lua: &Lua, atom: &Atom, wrap: Wrap) -> TermExplain {
    let core = shared(lua);
    let wrap_name = match wrap {
        Wrap::Plain => "plain",
        Wrap::Optional => "optional",
        Wrap::Inspect => "inspect",
    };
    let (level, seen) = probe_atom(lua, atom, &HashMap::new());
    let (text, items) = match atom {
        Atom::Empty => (String::new(), Vec::new()),
        Atom::Code { code, count } => {
            let name = item_name(&core.borrow(), code);
            let have = current_count(lua, code);
            (name.clone(), vec![ItemCount { code: code.clone(), name, have, need: Some(*count) }])
        }
        Atom::Ref(path) => (path.clone(), Vec::new()),
        Atom::Func { name, args, count, .. } => {
            let mut text = name.replace('_', " ");
            if !args.is_empty() {
                text.push(' ');
                text.push_str(&args.join(", "));
            }
            if *count > 1 {
                text.push_str(&format!(" ≥ {count}"));
            }
            let mut items = Vec::new();
            for code in &seen {
                let have = current_count(lua, code);
                // A failing script is tried with more of each item it looked
                // at, one item at a time, the others as they are.
                let need = if level == level::NONE { needed_count(lua, atom, code, have) } else { None };
                items.push(ItemCount { code: code.clone(), name: item_name(&core.borrow(), code), have, need });
            }
            (text, items)
        }
    };
    TermExplain { text, wrap: wrap_name, level, items }
}

fn explain_scope(lua: &Lua, name: String, kind: &'static str, rules: &Rules) -> ScopeExplain {
    let mut level = level::NONE;
    let mut alts = Vec::new();
    for alt in &rules.alts {
        let mut lvl = level::NORMAL;
        let mut terms = Vec::new();
        for t in alt {
            let e = explain_term(lua, &t.atom, t.wrap);
            lvl = fold_term(lvl, t.wrap, e.level);
            terms.push(e);
        }
        level = level.max(lvl);
        alts.push(AltExplain { level: lvl, terms });
    }
    ScopeExplain { name, kind, level, alts }
}

/// A loaded pack with its scripts running.
pub struct Runtime {
    lua: Lua,
    core: Shared,
    clock: Rc<Clock>,
}

impl Runtime {
    /// Loads a pack by running `scripts/init.lua`. If the pack has no init
    /// script, or it loads no data at all, falls back to reading the
    /// scripts for load calls.
    pub fn open(path: &Path, variant: &str) -> Result<Self, PackError> {
        let pack = Pack::open_empty(path, variant)?;
        let variant = pack.variant.clone();
        let core = Rc::new(RefCell::new(Core {
            state: TrackerState { items: Vec::new(), sections: Vec::new() },
            pack,
            badges: Vec::new(),
            highlights: Vec::new(),
            ap: ApInfo { team: -1, slot: -1, ..Default::default() },
            outgoing: Vec::new(),
            ui_hints: Vec::new(),
            log: VecDeque::new(),
            levels: Levels::default(),
            lua_items: Vec::new(),
            lua_codes: HashMap::new(),
            ap_locations: None,
            handlers: HashMap::new(),
            watches: Vec::new(),
            section_watchers: Vec::new(),
            changed_items: Vec::new(),
            changed_sections: Vec::new(),
            firing: false,
            memo: None,
            probe: None,
            reported: HashSet::new(),
        }));
        let lua = Lua::new_with(StdLib::ALL_SAFE, LuaOptions::default())
            .map_err(|e| PackError::Lua(e.to_string()))?;
        lua.set_app_data(core.clone());
        install_api(&lua, &variant).map_err(|e| PackError::Lua(e.to_string()))?;
        let clock = Rc::new(Clock::default());
        clock.watch(&lua).map_err(|e| PackError::Lua(e.to_string()))?;
        let rt = Runtime { lua, core, clock };
        let _timed = rt.clock.start();

        let has_init = rt.core.borrow().pack.resolve("scripts/init.lua").is_some();
        if has_init {
            load_script(&rt.lua, "scripts/init.lua");
        }
        let loaded_nothing = {
            let c = rt.core.borrow();
            c.pack.items.is_empty() && c.pack.locations.locations.is_empty() && c.pack.layouts.is_empty()
        };
        if loaded_nothing {
            let mut c = rt.core.borrow_mut();
            let plan = scan::plan(&|p| c.pack.read(p).map(|b| String::from_utf8_lossy(&b).into_owned()));
            let mut calls = plan.calls;
            if calls.is_empty() {
                c.pack.load_conventional(&mut calls);
            }
            for call in calls {
                c.pack.add_file(call.kind, &call.path);
            }
        }
        rt.core.borrow_mut().sync();
        fire(&rt.lua);
        rt.map_lua_codes();
        rt.evaluate();
        Ok(rt)
    }

    pub fn core(&self) -> std::cell::Ref<'_, Core> {
        self.core.borrow()
    }

    /// Finds which Lua item provides each layout code no JSON item does.
    fn map_lua_codes(&self) {
        let (codes, items) = {
            let c = self.core.borrow();
            let mut codes = HashSet::new();
            for v in c.pack.layouts.values() {
                collect_codes(v, &mut codes);
            }
            codes.retain(|code| c.pack.find_item(code).is_none());
            let items: Vec<Table> = c.lua_items.iter().filter_map(|k| self.lua.registry_value(k).ok()).collect();
            (codes, items)
        };
        let mut map = HashMap::new();
        for code in codes {
            for (i, t) in items.iter().enumerate() {
                if let Ok(LuaValue::Function(f)) = t.get::<LuaValue>("CanProvideCodeFunc")
                    && f.call::<LuaValue>((t.clone(), code.as_str())).map(|v| truthy(&v)).unwrap_or(false)
                {
                    map.insert(code.clone(), i);
                    break;
                }
            }
        }
        self.core.borrow_mut().lua_codes = map;
    }

    /// Why a section (following a reference to the one it tracks) has its
    /// level under the pack's rules. `None` for an unknown section.
    pub fn explain_section(&self, section: usize) -> Option<RuleExplain> {
        let _timed = self.clock.start();
        let lua = &self.lua;
        let (target, chain) = {
            let mut c = self.core.borrow_mut();
            c.sync();
            let l = &c.pack.locations;
            l.sections.get(section)?;
            let target = l.target(section)?;
            let mut chain = Vec::new();
            let mut cur = Some(l.sections[target].location);
            while let Some(li) = cur {
                chain.push(li);
                cur = l.locations[li].parent;
            }
            chain.reverse();
            (target, chain)
        };
        let mut scopes = Vec::new();
        for li in chain {
            let (name, rules) = {
                let c = self.core.borrow();
                (c.pack.locations.locations[li].name.clone(), c.pack.location_access.get(li).cloned())
            };
            if let Some(r) = rules.filter(|r| !r.is_empty()) {
                scopes.push(explain_scope(lua, name, "location", &r));
            }
        }
        let (name, rules) = {
            let c = self.core.borrow();
            (c.pack.locations.sections[target].name.clone(), c.pack.section_access.get(target).cloned())
        };
        if let Some(r) = rules.filter(|r| !r.is_empty()) {
            scopes.push(explain_scope(lua, name, "section", &r));
        }
        let level = with_memo(lua, |lua| section_level(lua, target));
        Some(RuleExplain { level, scopes })
    }

    /// Reruns the logic pass and stores the result.
    pub fn evaluate(&self) {
        let _timed = self.clock.start();
        let levels = evaluate_all(&self.lua);
        self.core.borrow_mut().levels = levels;
    }

    /// AP location id → the sections it checks, read from the pack's
    /// `LOCATION_MAPPING` global (the usual AP pack convention: id → list of
    /// `"@Location/Section"` codes). Empty when the pack has none.
    pub fn location_mapping(&self) -> Rc<HashMap<i64, Vec<usize>>> {
        let _timed = self.clock.start();
        if let Some(m) = &self.core.borrow().ap_locations {
            return m.clone();
        }
        let mut map: HashMap<i64, Vec<usize>> = HashMap::new();
        if let Ok(LuaValue::Table(t)) = self.lua.globals().get::<LuaValue>("LOCATION_MAPPING") {
            let mut c = self.core.borrow_mut();
            c.sync();
            let locs = &c.pack.locations;
            let mut codes = Vec::new();
            for (k, v) in t.pairs::<LuaValue, LuaValue>().flatten() {
                let Some(id) = number(&k).map(|n| n as i64) else { continue };
                codes.clear();
                collect_location_codes(&v, &mut codes, 0);
                let secs: Vec<usize> =
                    codes.iter().filter_map(|code| locs.find_section(code)).map(|s| locs.target(s).unwrap_or(s)).collect();
                if !secs.is_empty() {
                    map.entry(id).or_default().extend(secs);
                }
            }
        }
        let m = Rc::new(map);
        if !m.is_empty() {
            self.core.borrow_mut().ap_locations = Some(m.clone());
        }
        m
    }

    /// The pack's levels with section reachability taken from Universal
    /// Tracker instead: sections mapped to an in-logic location are Normal,
    /// to a glitched one Sequence Break, otherwise None, except that the
    /// pack's own sequence breaks stay: Universal Tracker only reports
    /// breaks for worlds with glitch logic, so a world without it would
    /// lose them. Sections the pack does not map keep the pack's own logic.
    /// Visibility stays the pack's.
    pub fn ut_levels(&self, in_logic: &HashSet<i64>, glitched: &HashSet<i64>) -> Levels {
        let _timed = self.clock.start();
        let map = self.location_mapping();
        let mut over: HashMap<usize, u8> = HashMap::new();
        for (id, secs) in map.iter() {
            let l = if in_logic.contains(id) {
                level::NORMAL
            } else if glitched.contains(id) {
                level::SEQUENCE_BREAK
            } else {
                level::NONE
            };
            for &s in secs {
                let e = over.entry(s).or_insert(level::NONE);
                *e = (*e).max(l);
            }
        }
        let c = self.core.borrow();
        let mut out = c.levels.clone();
        for si in 0..out.sections.len() {
            let t = c.pack.locations.target(si).unwrap_or(si);
            if let Some(&l) = over.get(&t) {
                let own = c.levels.sections[si];
                out.sections[si] = if l == level::NONE && own == level::SEQUENCE_BREAK { own } else { l };
            }
        }
        let pins = c.pack.locations.pins();
        out.pins = pin_levels(&c, &pins, &out.sections, &out.section_visible);
        out
    }

    pub fn lua_item_looks(&self) -> Vec<LuaItemLook> {
        let _timed = self.clock.start();
        let items: Vec<Table> = {
            let c = self.core.borrow();
            c.lua_items.iter().filter_map(|k| self.lua.registry_value(k).ok()).collect()
        };
        items
            .iter()
            .map(|t| {
                let icon: LuaValue = t.get("Icon").unwrap_or(LuaValue::Nil);
                let (img, mods) = image_ref(&icon);
                let extra: Option<String> = t.get::<LuaValue>("IconMods").ok().and_then(|v| string(&v));
                let img_mods = [mods, extra].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
                LuaItemLook {
                    name: t.get::<LuaValue>("Name").ok().and_then(|v| string(&v)).unwrap_or_default(),
                    img,
                    img_mods: Some(img_mods).filter(|s| !s.is_empty()),
                    badge: t.get::<LuaValue>("BadgeText").ok().and_then(|v| string(&v)).filter(|s| !s.is_empty()),
                }
            })
            .collect()
    }

    /// The current dynamic state, serialized.
    pub fn dyn_state(&self) -> Value {
        let _timed = self.clock.start();
        let looks = self.lua_item_looks();
        let c = self.core.borrow();
        serde_json::to_value(DynState {
            items: &c.state.items,
            badges: &c.badges,
            sections: &c.state.sections,
            highlights: &c.highlights,
            levels: &c.levels,
            lua_items: looks,
            lua_codes: &c.lua_codes,
        })
        .unwrap_or(Value::Null)
    }

    fn after_change(&self, changes: crate::Changes) {
        {
            let mut c = self.core.borrow_mut();
            c.changed_items.extend(changes.items.iter().map(|(i, _)| *i));
            c.changed_sections.extend(changes.sections.iter().map(|(i, _)| *i));
        }
        fire(&self.lua);
        self.evaluate();
    }

    pub fn click_item(&self, index: usize, button: Button) {
        let _timed = self.clock.start();
        let ch = {
            let mut c = self.core.borrow_mut();
            let Core { pack, state, .. } = &mut *c;
            state.click_item(pack, index, button)
        };
        self.after_change(ch);
    }

    pub fn click_lua_item(&self, index: usize, button: Button) {
        let _timed = self.clock.start();
        let item: Option<Table> = {
            let c = self.core.borrow();
            c.lua_items.get(index).and_then(|k| self.lua.registry_value(k).ok())
        };
        let Some(t) = item else { return };
        let name = match button {
            Button::Left => "OnLeftClickFunc",
            Button::Right => "OnRightClickFunc",
        };
        if let Ok(LuaValue::Function(f)) = t.get::<LuaValue>(name)
            && let Err(e) = f.call::<()>(t.clone())
        {
            self.core.borrow_mut().report(format!("{name}: {e}"));
        }
        fire(&self.lua);
        self.evaluate();
    }

    pub fn set_section(&self, index: usize, available: i64) {
        let _timed = self.clock.start();
        let ch = {
            let mut c = self.core.borrow_mut();
            let Core { pack, state, .. } = &mut *c;
            state.set_section(pack, index, available)
        };
        self.after_change(ch);
    }

    pub fn toggle_hosted(&self, index: usize) {
        let _timed = self.clock.start();
        let ch = {
            let mut c = self.core.borrow_mut();
            let Core { pack, state, .. } = &mut *c;
            state.toggle_hosted(pack, index)
        };
        self.after_change(ch);
    }

    /// Back to the pack's initial state.
    pub fn reset(&self) {
        let _timed = self.clock.start();
        {
            let mut c = self.core.borrow_mut();
            c.state = TrackerState::new(&c.pack);
            c.badges.iter_mut().for_each(|b| *b = None);
            c.highlights.iter_mut().for_each(|h| *h = 0);
        }
        self.evaluate();
    }

    pub fn saved(&self) -> SavedState {
        let c = self.core.borrow();
        c.state.saved(&c.pack)
    }

    pub fn restore(&self, saved: &SavedState) {
        let _timed = self.clock.start();
        {
            let mut c = self.core.borrow_mut();
            let Core { pack, state, .. } = &mut *c;
            state.restore(pack, saved);
        }
        self.evaluate();
    }

    pub fn take_outgoing(&self) -> Vec<Outgoing> {
        std::mem::take(&mut self.core.borrow_mut().outgoing)
    }

    pub fn take_ui_hints(&self) -> Vec<(String, String)> {
        std::mem::take(&mut self.core.borrow_mut().ui_hints)
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.core.borrow().log.iter().cloned().collect()
    }

    fn handlers(&self, kind: Handler) -> Vec<Function> {
        let c = self.core.borrow();
        c.handlers
            .get(&kind)
            .map(|l| l.iter().filter_map(|(_, k)| self.lua.registry_value(k).ok()).collect())
            .unwrap_or_default()
    }

    fn call_handlers(&self, kind: Handler, args: impl Fn() -> mlua::Result<Variadic<LuaValue>>) {
        for f in self.handlers(kind) {
            let res = args().and_then(|a| f.call::<()>(a));
            if let Err(e) = res {
                self.core.borrow_mut().report(format!("{kind:?} handler: {e}"));
            }
            fire(&self.lua);
        }
    }

    fn set_ap_globals(&self) -> mlua::Result<()> {
        let ap = self.core.borrow().ap.clone();
        let t: Table = self.lua.globals().get("Archipelago")?;
        t.set("PlayerNumber", if ap.connected { ap.slot } else { -1 })?;
        t.set("TeamNumber", if ap.connected { ap.team } else { -1 })?;
        t.set("CheckedLocations", self.lua.create_sequence_from(ap.checked.iter().copied())?)?;
        t.set("MissingLocations", self.lua.create_sequence_from(ap.missing.iter().copied())?)?;
        Ok(())
    }

    /// A slot was connected (or this pack was bound to one): reset through
    /// the clear handlers, then replay checked locations.
    pub fn ap_connected(&self, info: ApInfo, slot_data: &Value) {
        let _timed = self.clock.start();
        let checked = info.checked.clone();
        self.core.borrow_mut().ap = ApInfo { connected: true, ..info };
        if let Err(e) = self.set_ap_globals() {
            self.core.borrow_mut().report(format!("Archipelago globals: {e}"));
        }
        self.call_handlers(Handler::Clear, || Ok(Variadic::from_iter([to_lua(&self.lua, slot_data)?])));
        self.locations_checked(&checked, false);
        self.map_lua_codes();
        self.evaluate();
    }

    pub fn ap_disconnected(&self) {
        let _timed = self.clock.start();
        self.core.borrow_mut().ap.connected = false;
        let _ = self.set_ap_globals();
    }

    /// Items received, starting at `start` in the slot's item list.
    pub fn ap_items(&self, start: usize, items: &[(i64, String, i64)]) {
        let _timed = self.clock.start();
        for (n, (id, name, player)) in items.iter().enumerate() {
            let index = (start + n) as i64;
            self.call_handlers(Handler::Item, || {
                Ok(Variadic::from_iter([
                    LuaValue::Integer(index),
                    LuaValue::Integer(*id),
                    LuaValue::String(self.lua.create_string(name)?),
                    LuaValue::Integer(*player),
                ]))
            });
        }
        self.evaluate();
    }

    fn locations_checked(&self, ids: &[i64], update_lists: bool) {
        if update_lists {
            {
                let mut c = self.core.borrow_mut();
                for id in ids {
                    if !c.ap.checked.contains(id) {
                        c.ap.checked.push(*id);
                    }
                    c.ap.missing.retain(|m| m != id);
                }
            }
            let _ = self.set_ap_globals();
        }
        for &id in ids {
            let name = self.core.borrow().ap.location_names.get(&id).cloned().unwrap_or_default();
            self.call_handlers(Handler::Location, || {
                Ok(Variadic::from_iter([LuaValue::Integer(id), LuaValue::String(self.lua.create_string(&name)?)]))
            });
        }
    }

    pub fn ap_locations(&self, ids: &[i64]) {
        let _timed = self.clock.start();
        self.locations_checked(ids, true);
        self.evaluate();
    }

    pub fn ap_retrieved(&self, key: &str, value: &Value) {
        let _timed = self.clock.start();
        self.call_handlers(Handler::Retrieved, || {
            Ok(Variadic::from_iter([LuaValue::String(self.lua.create_string(key)?), to_lua(&self.lua, value)?]))
        });
        self.evaluate();
    }

    pub fn ap_set_reply(&self, key: &str, value: &Value, original: &Value) {
        let _timed = self.clock.start();
        self.call_handlers(Handler::SetReply, || {
            Ok(Variadic::from_iter([
                LuaValue::String(self.lua.create_string(key)?),
                to_lua(&self.lua, value)?,
                to_lua(&self.lua, original)?,
            ]))
        });
        self.evaluate();
    }

    pub fn ap_bounced(&self, data: &Value) {
        let _timed = self.clock.start();
        self.call_handlers(Handler::Bounced, || Ok(Variadic::from_iter([to_lua(&self.lua, data)?])));
        self.evaluate();
    }
}

/// `"@Location/Section"` strings in a mapping entry, also one level of
/// nested lists.
fn collect_location_codes(v: &LuaValue, out: &mut Vec<String>, depth: u8) {
    match v {
        LuaValue::String(s) => {
            if let Ok(s) = s.to_str()
                && s.starts_with('@')
            {
                out.push(s.to_string());
            }
        }
        LuaValue::Table(t) if depth < 2 => {
            for x in t.clone().sequence_values::<LuaValue>().flatten() {
                collect_location_codes(&x, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// Item codes used by `item` and `itemgrid` layout nodes.
fn collect_codes(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Object(o) => {
            match o.get("type").and_then(Value::as_str) {
                Some("item") => {
                    if let Some(c) = o.get("item").and_then(Value::as_str) {
                        out.insert(c.to_owned());
                    }
                }
                Some("itemgrid") => {
                    if let Some(rows) = o.get("rows").and_then(Value::as_array) {
                        for row in rows.iter().filter_map(Value::as_array) {
                            for c in row.iter().filter_map(Value::as_str) {
                                out.insert(c.to_owned());
                            }
                        }
                    }
                }
                _ => {}
            }
            for child in o.values() {
                collect_codes(child, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_codes(x, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn pack(init: &str) -> (tempfile::TempDir, Runtime) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let w = |p: &str, t: &str| {
            let path = root.join(p);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, t).unwrap();
        };
        w("manifest.json", r#"{"name": "T", "package_uid": "t", "game_name": "G"}"#);
        w(
            "items/items.json",
            r#"[{"name": "Bow", "type": "toggle", "codes": "bow"},
                {"name": "Sword", "type": "progressive", "allow_disabled": true,
                 "stages": [{"codes": "sword1"}, {"codes": "sword2"}]},
                {"name": "Keys", "type": "consumable", "codes": "key", "max_quantity": 5}]"#,
        );
        w("maps/maps.json", r#"[{"name": "World", "img": "w.png"}]"#);
        w(
            "locations/l.json",
            r#"[{"name": "Cave", "access_rules": ["bow"],
                 "map_locations": [{"map": "World", "x": 1, "y": 2}],
                 "sections": [{"name": "Chest"}, {"name": "Deep", "access_rules": ["$keys|2"]}]},
                {"name": "Hidden", "visibility_rules": ["$flag"],
                 "map_locations": [{"map": "World", "x": 5, "y": 5}],
                 "sections": [{"name": "Thing", "access_rules": ["[sword2]"]}]},
                {"name": "Overview", "map_locations": [{"map": "World", "x": 9, "y": 9}],
                 "sections": [{"ref": "Hidden/Thing"}, {"ref": "Cave/Chest"}]}]"#,
        );
        w("layouts/t.json", r#"{"tracker_default": {"type": "itemgrid", "rows": [["bow", "magic"]]}}"#);
        w("scripts/helpers.lua", "local M = {} function M.double(n) return n * 2 end return M");
        w("scripts/init.lua", init);
        let rt = Runtime::open(root, "").unwrap();
        (dir, rt)
    }

    const INIT: &str = r#"
        Tracker:AddItems("items/items.json")
        Tracker:AddMaps("maps/maps.json")
        Tracker:AddLocations("locations/l.json")
        Tracker:AddLayouts("layouts/t.json")
        local h = require("helpers")
        FLAG = false
        function flag() return FLAG end
        function keys(n) return Tracker:ProviderCountForCode("key") >= tonumber(n) end
        watched = 0
        ScriptHost:AddWatchForCode("w", "bow", function(code) watched = watched + 1 end)
        local magic = ScriptHost:CreateLuaItem()
        magic.Name = "Magic"
        magic.Icon = ImageReference:FromPackRelativePath("m.png")
        magic.CanProvideCodeFunc = function(self, code) return code == "magic" end
        magic.ProvidesCodeFunc = function(self, code) if code == "magic" and self:Get("on") then return 1 end return 0 end
        magic.OnLeftClickFunc = function(self) self:Set("on", not self:Get("on")) end
        received = {}
        Archipelago:AddClearHandler("c", function(sd) FLAG = sd.flag; slot_seen = sd.n end)
        Archipelago:AddItemHandler("i", function(index, id, name, player)
            table.insert(received, index .. ":" .. name)
            local o = Tracker:FindObjectForCode(name)
            if o then o.Active = true end
        end)
        Archipelago:AddLocationHandler("l", function(id, name)
            local s = Tracker:FindObjectForCode("@Cave/Chest")
            s.AvailableChestCount = s.AvailableChestCount - 1
        end)
        Archipelago:AddRetrievedHandler("r", function(k, v) last_retrieved = k end)
        LOCATION_MAPPING = { [100] = {"@Cave/Chest"}, [101] = {"@Cave/Deep"}, [102] = {{"@Hidden/Thing"}}, [103] = {"bow"} }
        print("doubled", h.double(21))
    "#;

    fn global<T: mlua::FromLua>(rt: &Runtime, name: &str) -> T {
        rt.lua.globals().get(name).unwrap()
    }

    #[test]
    fn explains_rules() {
        let (_d, rt) = pack(INIT);
        // Cave/Deep: the location needs the bow, the section two keys.
        let e = rt.explain_section(1).unwrap();
        assert_eq!(e.level, level::NONE);
        assert_eq!(e.scopes.len(), 2);
        let cave = &e.scopes[0];
        assert_eq!((cave.name.as_str(), cave.kind, cave.level), ("Cave", "location", level::NONE));
        let bow = &cave.alts[0].terms[0];
        assert_eq!(bow.text, "Bow");
        assert_eq!((bow.items[0].have, bow.items[0].need), (0, Some(1)));
        // The script's item lookup is seen, and how many keys it wants is
        // found by trying counts.
        let keys = &e.scopes[1].alts[0].terms[0];
        assert_eq!(keys.text, "keys 2");
        assert_eq!(keys.items.len(), 1);
        assert_eq!((keys.items[0].code.as_str(), keys.items[0].have, keys.items[0].need), ("key", 0, Some(2)));

        // Hidden/Thing: a missing optional item is a sequence break.
        let e = rt.explain_section(2).unwrap();
        assert_eq!(e.level, level::SEQUENCE_BREAK);
        let t = &e.scopes[0].alts[0].terms[0];
        assert_eq!((t.wrap, t.level, t.text.as_str()), ("optional", level::NONE, "Sword"));
        assert!(rt.explain_section(99).is_none());
        // A script reading two items, like a level check that one item
        // lowers: each is tried alone, the other as it is.
        rt.lua
            .load(r#"function lvl(n) local c = tonumber(n)
                if Tracker:ProviderCountForCode("bow") > 0 then c = c - 1 end
                return Tracker:ProviderCountForCode("key") >= c end"#)
            .exec()
            .unwrap();
        let atom = Atom::Func { name: "lvl".into(), args: vec!["4".into()], count: 1, as_level: false };
        assert_eq!(needed_count(&rt.lua, &atom, "key", 0), Some(4));
        assert_eq!(needed_count(&rt.lua, &atom, "bow", 0), None);
        // Explaining leaves no probe behind: counts are real again.
        rt.click_item(2, Button::Left);
        rt.click_item(2, Button::Left);
        let keys = &rt.explain_section(1).unwrap().scopes[1].alts[0].terms[0];
        assert_eq!((keys.level, keys.items[0].have, keys.items[0].need), (level::NORMAL, 2, None));
    }

    #[test]
    fn runs_scripts_and_evaluates() {
        let (_d, rt) = pack(INIT);
        assert_eq!(rt.log_lines(), vec!["doubled\t42"]);
        assert_eq!(rt.core().lua_codes.get("magic"), Some(&0));
        // Cave needs the bow; Hidden is invisible until FLAG. (The third pin,
        // Overview, only mirrors these: see refs_hide_with_their_target.)
        assert_eq!(rt.core().levels.pins[..2], [level::NONE, level::SEQUENCE_BREAK]);
        assert_eq!(rt.core().levels.pin_visible[..2], [true, false]);

        rt.click_item(0, Button::Left);
        assert_eq!(global::<i64>(&rt, "watched"), 1);
        // Chest is reachable, Deep is not: partial.
        assert_eq!(rt.core().levels.pins[0], level::PARTIAL);
        rt.click_item(2, Button::Left);
        rt.click_item(2, Button::Left);
        assert_eq!(rt.core().levels.pins[0], level::NORMAL);
        rt.set_section(0, 0);
        rt.set_section(1, 0);
        assert_eq!(rt.core().levels.pins[0], level::CLEARED);

        // Lua items take clicks and provide codes.
        rt.click_lua_item(0, Button::Left);
        assert_eq!(with_memo(&rt.lua, |lua| provider_count(lua, "magic")), 1);
        assert_eq!(rt.lua_item_looks()[0].img.as_deref(), Some("m.png"));
    }

    #[test]
    fn archipelago_handlers() {
        let (_d, rt) = pack(INIT);
        let mut info = ApInfo { team: 0, slot: 3, ..Default::default() };
        info.location_names.insert(77, "Cave - Chest".into());
        rt.ap_connected(info, &json!({"flag": true, "n": 5, "nothing": null}));
        assert_eq!(global::<i64>(&rt, "slot_seen"), 5);
        assert!(rt.core().levels.pin_visible[1]);
        let pn: i64 = rt.lua.load("return Archipelago.PlayerNumber").eval().unwrap();
        assert_eq!(pn, 3);

        rt.ap_items(0, &[(1, "Bow".into(), 3), (2, "Sword".into(), 1)]);
        let rec: Vec<String> = global::<Table>(&rt, "received").sequence_values().map(Result::unwrap).collect();
        assert_eq!(rec, vec!["0:Bow", "1:Sword"]);
        assert!(rt.core().state.items[0].active);

        rt.ap_locations(&[77]);
        assert_eq!(rt.core().state.sections[0], 0);

        rt.ap_retrieved("key", &json!([1, 2]));
        assert_eq!(global::<String>(&rt, "last_retrieved"), "key");

        let n = rt.lua.load(r#"Archipelago:Get({"a"}) Archipelago:SetNotify("b") Archipelago:LocationChecks({1})"#).exec();
        assert!(n.is_ok());
        assert_eq!(rt.take_outgoing(), vec![Outgoing::Get(vec!["a".into()]), Outgoing::SetNotify(vec!["b".into()])]);
    }

    #[test]
    fn universal_tracker_levels() {
        let (_d, rt) = pack(INIT);
        let m = rt.location_mapping();
        assert_eq!((m.len(), m[&100].clone(), m[&102].clone()), (3, vec![0], vec![2]));
        let set = |v: &[i64]| v.iter().copied().collect::<HashSet<i64>>();
        // The pack itself rates section 2 a sequence break; that survives
        // UT having it out of logic (see the end).
        assert_eq!(rt.core().levels.sections[2], level::SEQUENCE_BREAK);
        rt.core.borrow_mut().levels.sections[2] = level::NONE;
        let l = rt.ut_levels(&set(&[100]), &set(&[101]));
        assert_eq!(&l.sections[..3], &[level::NORMAL, level::SEQUENCE_BREAK, level::NONE]);
        assert_eq!(l.pins[0], level::NORMAL);
        let l = rt.ut_levels(&set(&[]), &set(&[]));
        assert_eq!(l.pins[0], level::NONE);
        // The pack's own levels are untouched.
        assert_eq!(rt.core().levels.pins[0], level::NONE);
        rt.set_section(0, 0);
        assert_eq!(rt.ut_levels(&set(&[101]), &set(&[])).pins[0], level::NORMAL);
        // The pack's sequence breaks survive where UT has the location out
        // of logic, but UT's in-logic still wins.
        rt.core.borrow_mut().levels.sections[2] = level::SEQUENCE_BREAK;
        assert_eq!(rt.ut_levels(&set(&[]), &set(&[])).sections[2], level::SEQUENCE_BREAK);
        assert_eq!(rt.ut_levels(&set(&[102]), &set(&[])).sections[2], level::NORMAL);
    }

    #[test]
    fn refs_hide_with_their_target() {
        let (_d, rt) = pack(INIT);
        // Sections 3 and 4 mirror Hidden/Thing and Cave/Chest; Hidden is
        // hidden until the slot data sets the flag.
        let v = |rt: &Runtime| rt.core().levels.section_visible[3..5].to_vec();
        assert_eq!(v(&rt), vec![false, true]);
        assert!(rt.core().levels.pin_visible[2], "the pin still shows its visible ref");
        rt.ap_connected(ApInfo::default(), &json!({"flag": true}));
        assert_eq!(v(&rt), vec![true, true]);
    }

    #[test]
    fn sandbox_blocks_files() {
        let (_d, rt) = pack("Tracker:AddItems('items/items.json')");
        for code in ["return io", "return os.execute", "return dofile", "return package.loadlib"] {
            let v: LuaValue = rt.lua.load(code).eval().unwrap();
            assert!(matches!(v, LuaValue::Nil), "{code}");
        }
        // Not through Lua's own module loaders either, or as compiled code.
        assert!(rt.lua.load("return package.searchers or package.searchpath").eval::<LuaValue>().unwrap().is_nil());
        let v: LuaValue = rt.lua.load("return (load(string.dump(function() return 7 end)))").eval().unwrap();
        assert!(v.is_nil());
        // Text still loads, with an environment of its own or without.
        let n: i64 = rt.lua.load("x = 1; return load('return x')() + load('return x', 'c', 't', {x = 2})()").eval().unwrap();
        assert_eq!(n, 3);
    }

    #[test]
    fn stops_scripts_that_never_end() {
        let started = Instant::now();
        // At load, though the script catches errors.
        let (_d, rt) = pack("Tracker:AddItems('items/items.json')\nfunction spin() while true do pcall(function() end) end end\nspin()");
        assert!(rt.log_lines().iter().any(|l| l.contains("took too long")), "{:?}", rt.log_lines());
        // Later ones get less time, and what does end still runs.
        let _timed = rt.clock.start();
        assert!(rt.lua.load("coroutine.wrap(spin)()").exec().is_err());
        drop(_timed);
        let _timed = rt.clock.start();
        assert_eq!(rt.lua.load("return 1 + 1").eval::<i64>().unwrap(), 2);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
