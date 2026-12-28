//! Which checks are in logic, and saying so when a pickup adds some or a
//! player enters go mode: everything their goal needs is in logic.
//!
//! Universal Tracker works it out for every slot it can. For the others
//! (no apworld or YAML here, or logic turned off on a small machine), the
//! apps of the people playing send what they worked out themselves.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use brigantine_ap::{SlotId, UtInput};
use brigantine_ut::{Host, RunState, SlotLogic, UtManager, UtSnapshot, UtStatus};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore, mpsc, watch};

use crate::config::LogicConfig;
use crate::discord::{Notice, Notices};
use crate::store::{Found, Player, Store};
use crate::worker::now_ms;

/// After the bridge fails, how long until it is started again.
const RESTART: [Duration; 3] = [Duration::from_secs(60), Duration::from_secs(300), Duration::from_secs(1800)];

/// Lets a burst of items or hints settle before trying the hinted items.
const SETTLE: Duration = Duration::from_secs(1);

/// Per player, the progression items hinted for them and not found yet.
pub type Hinted = HashMap<Player, BTreeSet<String>>;

/// A slot's logic from an app, over its live socket.
#[derive(Debug, Clone, Deserialize)]
pub struct AppLogic {
    pub team: i64,
    pub slot: i64,
    pub in_logic: u32,
    pub breaks: u32,
    pub out: u32,
    #[serde(default)]
    pub goal: Option<String>,
    /// How many checks a pickup just put in logic; 0 for a plain update.
    #[serde(default)]
    pub new: u32,
    /// How many items the slot had then, which tells pickups apart when
    /// several apps report the same one.
    #[serde(default)]
    pub items: u32,
}

enum Msg {
    Room(i64),
    /// Universal Tracker's answer, and whether it followed a pickup.
    Tracker { player: Player, picked_up: bool, items: usize, logic: Box<SlotLogic> },
    App { room: i64, report: AppLogic },
    Failed,
}

/// Universal Tracker's name for a player. Unlike the session's ids it stays
/// the same when the relay reconnects, so nothing is generated again.
fn ut_id((team, slot): Player) -> SlotId {
    (team * 100_000 + slot) as SlotId
}

#[derive(Default)]
struct Inputs {
    room: Option<i64>,
    /// The latest input per slot, and whether a pickup changed it since
    /// Universal Tracker last read it.
    slots: HashMap<SlotId, (UtInput, bool)>,
    /// Slots being worked on: whether a pickup led to it, and how many
    /// items the slot had.
    working: HashMap<SlotId, (Player, bool, usize)>,
    /// The latest result per player, numbered so readers can tell what is new.
    lists: HashMap<Player, (u64, Arc<SlotLogic>)>,
    hinted: Hinted,
    /// How many checks each hinted item would put in logic, and the number
    /// of the list that was worked out with.
    opens: BTreeMap<Player, BTreeMap<String, (u64, u64)>>,
}

impl Inputs {
    /// A hinted item whose count is missing or from before the latest list.
    fn next_to_try(&self) -> Option<(Player, u64, String)> {
        self.hinted.iter().find_map(|(player, items)| {
            let (rev, _) = self.lists.get(player).filter(|(_, l)| l.ok)?;
            let known = self.opens.get(player);
            let item = items.iter().find(|i| known.and_then(|k| k.get(*i)).is_none_or(|(r, _)| r != rev))?;
            Some((*player, *rev, item.clone()))
        })
    }

    /// The counts worth showing. One from before the latest list stays until
    /// its new one is there.
    fn opens_json(&self) -> Value {
        let slots = self.opens.iter().filter_map(|(player, counts)| {
            let hinted = self.hinted.get(player)?;
            self.lists.get(player).filter(|(_, l)| l.ok)?;
            let items: BTreeMap<_, _> = counts.iter().filter(|(i, (_, n))| *n > 0 && hinted.contains(*i)).map(|(i, (_, n))| (i, n)).collect();
            (!items.is_empty()).then(|| json!({"team": player.0, "slot": player.1, "items": items}))
        });
        slots.collect()
    }
}

struct RelayHost {
    dir: String,
    inputs: Mutex<Inputs>,
    ut: UtManager,
    tx: mpsc::UnboundedSender<Msg>,
    /// The number of the last change to `Inputs::lists`.
    changed: Arc<watch::Sender<u64>>,
    /// Explaining keeps the bridge busy for seconds, so one at a time: slots
    /// that changed meanwhile then get their turn in between.
    explaining: Semaphore,
    /// Goes off when a list or the hinted items change.
    try_items: Notify,
    /// Goes off when the counts to show may have changed.
    opened: Arc<watch::Sender<()>>,
}

impl RelayHost {
    /// Changes the lists, and tells whoever is reading them.
    fn change_lists(&self, f: impl FnOnce(&mut Inputs, u64)) {
        let mut i = self.inputs.lock().unwrap();
        let rev = *self.changed.borrow() + 1;
        f(&mut i, rev);
        self.changed.send_replace(rev);
        drop(i);
        self.try_items.notify_one();
    }

    /// Tries the hinted items, one at a time, whenever something changed.
    async fn count_opens(self: Arc<Self>) {
        loop {
            self.try_items.notified().await;
            tokio::time::sleep(SETTLE).await;
            loop {
                let (room, next) = {
                    let i = self.inputs.lock().unwrap();
                    (i.room, i.next_to_try())
                };
                let Some((player, rev, item)) = next else { break };
                let started = Instant::now();
                let answer = self.ut.opens(ut_id(player), item.clone());
                // Everything else goes first, which can be a whole generation.
                let n = match tokio::task::spawn_blocking(move || answer.recv_timeout(brigantine_ut::EXPLAIN_TIMEOUT)).await {
                    Ok(Ok(Ok(n))) => n,
                    // Not an item this world can make, say.
                    Ok(Ok(Err(e))) => {
                        log::debug!("could not try {item} for slot {}: {e}", player.1);
                        0
                    }
                    // Asked again after the next change.
                    _ => break,
                };
                {
                    let mut i = self.inputs.lock().unwrap();
                    if i.room == room {
                        i.opens.entry(player).or_default().insert(item, (rev, n));
                    }
                }
                self.opened.send_replace(());
                // Leaves a slow world's machine at least half the time.
                tokio::time::sleep(started.elapsed().min(Duration::from_secs(5))).await;
            }
            // Also when nothing was tried: a list or a hint may be gone.
            self.opened.send_replace(());
        }
    }
}

/// The engine calls back into the host that owns it.
struct HostRef(Arc<RelayHost>);

impl Host for HostRef {
    fn archipelago_dir(&self) -> String {
        self.0.dir.clone()
    }

    fn ut_input(&self, slot: SlotId) -> Option<UtInput> {
        let mut i = self.0.inputs.lock().unwrap();
        let (input, picked_up) = i.slots.get_mut(&slot)?;
        let (input, picked_up) = (input.clone(), std::mem::take(picked_up));
        i.working.insert(slot, ((input.team, input.slot), picked_up, input.items.len()));
        Some(input)
    }

    fn connected_slots(&self) -> Vec<SlotId> {
        self.0.inputs.lock().unwrap().slots.keys().copied().collect()
    }

    /// Positions are for the apps' maps.
    fn watch_key(&self, _: SlotId, _: &str) {}

    fn changed(&self, snapshot: &UtSnapshot) {
        if snapshot.status.state == RunState::Failed {
            // They would no longer follow the game.
            self.0.change_lists(|i, _| i.lists.clear());
            let _ = self.0.tx.send(Msg::Failed);
        }
    }

    fn logic(&self, slot: SlotId, _: Option<(Vec<i64>, Vec<i64>)>) {
        // Missing when the room changed meanwhile: then this is the old room's.
        let player = self.0.inputs.lock().unwrap().working.remove(&slot);
        if let (Some((player, picked_up, items)), Some(logic)) = (player, self.0.ut.slot_logic(slot)) {
            let shared = Arc::new(logic.clone());
            self.0.change_lists(|i, rev| {
                if i.slots.contains_key(&slot) {
                    i.lists.insert(player, (rev, shared));
                }
            });
            let _ = self.0.tx.send(Msg::Tracker { player, picked_up, items, logic: Box::new(logic) });
        }
    }
}

/// The worker's and the API's way in.
#[derive(Clone)]
pub struct Logic {
    /// None when Universal Tracker is turned off.
    host: Option<Arc<RelayHost>>,
    tx: mpsc::UnboundedSender<Msg>,
    /// Kept here too: with logic off, readers wait on it for nothing.
    changed: Arc<watch::Sender<u64>>,
    opened: Arc<watch::Sender<()>>,
}

impl Logic {
    /// Whether full lists can be had here, not only counts.
    pub fn has_lists(&self) -> bool {
        self.host.is_some()
    }

    /// Goes off when any slot's list changes.
    pub fn list_changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// A slot's latest result and its number, if this is the room followed.
    pub fn list(&self, room: i64, player: Player) -> Option<(u64, Arc<SlotLogic>)> {
        let i = self.host.as_ref()?.inputs.lock().unwrap();
        (i.room == Some(room)).then(|| i.lists.get(&player).cloned())?
    }

    /// Which progression items are hinted and not found yet.
    pub fn set_hinted(&self, hinted: Hinted) {
        let Some(h) = &self.host else { return };
        {
            let mut i = h.inputs.lock().unwrap();
            i.opens.retain(|p, counts| {
                counts.retain(|item, _| hinted.get(p).is_some_and(|items| items.contains(item)));
                !counts.is_empty()
            });
            i.hinted = hinted;
        }
        h.try_items.notify_one();
    }

    /// Goes off when `opens` may have changed.
    pub fn opens_changes(&self) -> watch::Receiver<()> {
        self.opened.subscribe()
    }

    /// How many checks each hinted item would put in logic, per slot, if
    /// this is the room followed. Items that open nothing are left out.
    pub fn opens(&self, room: i64) -> Value {
        let Some(h) = &self.host else { return json!([]) };
        let i = h.inputs.lock().unwrap();
        if i.room == Some(room) { i.opens_json() } else { json!([]) }
    }

    /// Why one of a slot's checks is or is not in logic.
    pub async fn explain(&self, room: i64, player: Player, location: i64) -> Result<Value, String> {
        const NONE: &str = "The relay has no logic for this check right now.";
        let host = self.host.clone().ok_or(NONE)?;
        let _turn = host.explaining.acquire().await.map_err(|e| e.to_string())?;
        // Looked up only now, since waiting for a turn can take a while.
        let known = |l: &SlotLogic| l.ok && l.locations.iter().chain(&l.out_of_logic).any(|x| x.id == location);
        if !self.list(room, player).is_some_and(|(_, l)| known(&l)) {
            return Err(NONE.into());
        }
        let answer = host.ut.explain(ut_id(player), location);
        tokio::task::spawn_blocking(move || answer.recv_timeout(brigantine_ut::EXPLAIN_TIMEOUT))
            .await
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|_| Err("it took too long".into()))
            .map_err(|e| {
                // The reason can name folders here, so only the log has it.
                log::warn!("could not explain a check of slot {}: {e}", player.1);
                "The relay could not explain this check.".into()
            })
    }

    pub fn set_room(&self, room: i64) {
        if let Some(h) = &self.host {
            let mut i = h.inputs.lock().unwrap();
            if i.room != Some(room) {
                let old = std::mem::replace(&mut *i, Inputs { room: Some(room), ..Default::default() });
                drop(i);
                for id in old.slots.into_keys() {
                    h.ut.slot_removed(id);
                }
            }
        }
        let _ = self.tx.send(Msg::Room(room));
    }

    /// A slot's items or checks changed.
    pub fn update(&self, input: UtInput, picked_up: bool) {
        let Some(h) = &self.host else { return };
        let id = ut_id((input.team, input.slot));
        {
            let mut i = h.inputs.lock().unwrap();
            let picked_up = picked_up || i.slots.get(&id).is_some_and(|(_, p)| *p);
            i.slots.insert(id, (input, picked_up));
        }
        h.ut.slot_changed(id);
    }

    pub fn app_report(&self, room: i64, report: AppLogic) {
        let _ = self.tx.send(Msg::App { room, report });
    }

    /// Starts the bridge over, to read apworlds and YAMLs again.
    pub fn restart(&self) {
        if let Some(h) = &self.host {
            h.ut.start();
        }
    }

    /// How the bridge is doing; None when logic is turned off.
    pub fn status(&self) -> Option<UtStatus> {
        self.host.as_ref().map(|h| h.ut.snapshot().status)
    }

    /// Why a slot has no logic from here, for the admin.
    pub fn error(&self, player: Player) -> Option<String> {
        self.host.as_ref()?.ut.slot_logic(ut_id(player)).filter(|l| !l.ok)?.error
    }

    /// The Archipelago install in use.
    pub fn install_dir(&self) -> Option<std::path::PathBuf> {
        let h = self.host.as_ref()?;
        brigantine_ut::install::find_ap(&h.dir, &brigantine_ut::install::default_python()).map(|l| l.dir)
    }

    /// Stops the bridge process.
    pub async fn shut_down(&self) {
        if let Some(h) = &self.host {
            h.ut.stop();
            for _ in 0..20 {
                if matches!(h.ut.snapshot().status.state, RunState::Stopped | RunState::Failed) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

pub fn start(config: &LogicConfig, store: Store, notices: Notices, chat: mpsc::UnboundedSender<(Player, String)>) -> Logic {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let changed = Arc::new(watch::Sender::new(0));
    let opened = Arc::new(watch::Sender::new(()));
    let host = config.enabled.then(|| {
        let host = Arc::new(RelayHost {
            dir: config.archipelago_dir.clone(),
            inputs: Default::default(),
            ut: UtManager::new(),
            tx: tx.clone(),
            changed: changed.clone(),
            explaining: Semaphore::new(1),
            try_items: Notify::new(),
            opened: opened.clone(),
        });
        prepare(&host.dir);
        host.ut.start_worker(Arc::new(HostRef(host.clone())));
        tokio::spawn(host.clone().count_opens());
        host
    });
    let logic = Logic { host: host.clone(), tx, changed, opened };
    let mut book = Book::new(store, notices, Some(chat));
    tokio::spawn(async move {
        let mut failures = 0;
        while let Some(msg) = rx.recv().await {
            match msg {
                Msg::Room(room) => book.set_room(room),
                Msg::Tracker { player, picked_up, items, logic } => {
                    failures = 0;
                    book.tracker(player, picked_up, items, &logic);
                }
                Msg::App { room, report } => book.app(room, &report),
                Msg::Failed => {
                    // Until it is back, the apps' results count.
                    book.seen.clear();
                    let Some(h) = host.clone() else { continue };
                    let wait = RESTART[failures.min(RESTART.len() - 1)];
                    failures += 1;
                    log::warn!("logic stopped; starting it again in {} min", wait.as_secs() / 60);
                    tokio::spawn(async move {
                        tokio::time::sleep(wait).await;
                        h.ut.start();
                    });
                }
            }
        }
    });
    logic
}

/// Puts this version's bridge in the Archipelago install, and says so when
/// something it needs is missing.
fn prepare(dir: &str) {
    use brigantine_ut::{BridgeInstall, install};
    const APPS_ONLY: &str = "so logic comes only from players' apps";
    let Some(launch) = install::find_ap(dir, &install::default_python()) else {
        return log::warn!("no Archipelago install found, {APPS_ONLY}");
    };
    if !install::ut_installed(&launch.dir) {
        return log::warn!("Universal Tracker is not in {}, {APPS_ONLY}", launch.dir.display());
    }
    if install::bridge_install(&launch.dir) != BridgeInstall::Current {
        match install::install_bridge(&launch.dir) {
            Ok(path) => log::info!("installed the bridge: {}", path.display()),
            Err(e) => log::warn!("could not install the bridge, {APPS_ONLY}: {e}"),
        }
    }
}

/// Records results and decides what is news.
struct Book {
    store: Store,
    notices: Notices,
    chat: Option<mpsc::UnboundedSender<(Player, String)>>,
    room: Option<i64>,
    /// Checks in logic, as last seen, for the slots Universal Tracker is
    /// working out here.
    seen: HashMap<Player, HashSet<i64>>,
    /// The last logic event per player.
    last: HashMap<Player, Value>,
    /// The item count of the last pickup an app announced.
    announced: HashMap<Player, u32>,
    /// How many items a player had at the last result, so that the next one
    /// can name what came since.
    items: HashMap<Player, usize>,
    /// Who has been in go mode in this room, which is only news once.
    gone: HashSet<Player>,
}

impl Book {
    fn new(store: Store, notices: Notices, chat: Option<mpsc::UnboundedSender<(Player, String)>>) -> Self {
        Self { store, notices, chat, room: None, seen: HashMap::new(), last: HashMap::new(), announced: HashMap::new(), items: HashMap::new(), gone: HashSet::new() }
    }

    fn set_room(&mut self, room: i64) {
        if self.room == Some(room) {
            return;
        }
        self.room = Some(room);
        self.seen.clear();
        self.last.clear();
        self.announced.clear();
        self.items.clear();
        self.gone = self.store.gone(room).unwrap_or_else(|e| {
            log::error!("logic: {e}");
            HashSet::new()
        });
        match self.store.stats(room) {
            Ok(players) => {
                self.last.extend(players.into_iter().filter_map(|p| Some(((p.team, p.slot), p.logic?))));
            }
            Err(e) => log::error!("logic: {e}"),
        }
    }

    fn tracker(&mut self, player: Player, picked_up: bool, items: usize, logic: &SlotLogic) {
        if !logic.ok {
            self.seen.remove(&player);
            // An app's numbers beat none.
            if self.last.get(&player).is_some_and(|l| l["source"] == "app") {
                return;
            }
            let data = json!({"source": "relay", "missing": if logic.needs_yaml { "yaml" } else { "failed" }});
            if self.last.get(&player) != Some(&data) {
                // The reason can name folders here, so only the log has it.
                log::warn!("no logic for slot {}: {}", player.1, logic.error.as_deref().unwrap_or("unknown error"));
            }
            return self.counts(player, data);
        }
        let in_logic: HashSet<i64> = logic.locations.iter().filter(|l| !l.glitched).map(|l| l.id).collect();
        let data = json!({
            "source": "relay",
            "in_logic": in_logic.len(),
            "breaks": logic.locations.len() - in_logic.len(),
            "out": logic.out_of_logic.len(),
            "goal": logic.goal,
        });
        let go = self.enters_go(player, logic.goal.as_deref());
        self.counts(player, data);
        let had = self.items.insert(player, items);
        let before = self.seen.insert(player, in_logic);
        // Without a pickup (connecting, a new YAML, the bridge restarting)
        // this is only what there is to compare with next time.
        if let (true, Some(before)) = (picked_up, before) {
            let new = self.seen[&player].difference(&before).count();
            if new > 0 {
                self.announce(player, new, had.unwrap_or(items)..items);
            }
        }
        if go {
            self.announce_go(player, had.unwrap_or(items)..items);
        }
    }

    /// Whether this result puts a player in go mode for the first time. Not
    /// when it is the first known about them: it may be old news. Asked
    /// before the result is recorded.
    fn enters_go(&mut self, player: Player, goal: Option<&str>) -> bool {
        let known = self.last.get(&player).is_some_and(|l| l["in_logic"].is_u64());
        goal == Some("in") && self.gone.insert(player) && known
    }

    fn app(&mut self, room: i64, r: &AppLogic) {
        let player = (r.team, r.slot);
        // What was worked out before a restart or a failure does not count.
        let ours = self.seen.contains_key(&player);
        if self.room != Some(room) || ours || !matches!(self.store.slot(room, player), Ok(Some(_))) {
            return;
        }
        let goal = r.goal.as_deref().filter(|g| matches!(*g, "in" | "break"));
        let go = self.enters_go(player, goal);
        self.counts(player, json!({"source": "app", "in_logic": r.in_logic, "breaks": r.breaks, "out": r.out, "goal": goal}));
        let items = r.items as usize;
        let had = self.items.insert(player, items);
        if r.new > 0 && self.announced.get(&player).is_none_or(|items| r.items > *items) {
            self.announced.insert(player, r.items);
            self.announce(player, r.new as usize, had.unwrap_or(items)..items);
        }
        if go {
            self.announce_go(player, had.unwrap_or(items)..items);
        }
    }

    fn counts(&mut self, player: Player, data: Value) {
        if self.last.get(&player) == Some(&data) {
            return;
        }
        self.event("logic", player, &data);
        self.last.insert(player, data);
    }

    /// `items` are the ones that did it, by number.
    fn announce(&mut self, player: Player, new: usize, items: Range<usize>) {
        let Some((name, found)) = self.news(player, items) else { return };
        self.event("announce", player, &json!({"new": new, "items": found}));
        self.say(player, format!("{new} new {} in logic!", if new == 1 { "check" } else { "checks" }));
        self.notices.send(Notice::Logic { name, new, found });
    }

    fn announce_go(&mut self, player: Player, items: Range<usize>) {
        let Some((name, found)) = self.news(player, items) else { return };
        self.event("go", player, &json!({"items": found}));
        self.say(player, "Go mode! Everything I need for my goal is in logic.".into());
        self.notices.send(Notice::Go { name, found });
    }

    /// In the game's chat, as the player.
    fn say(&self, player: Player, text: String) {
        if let Some(chat) = &self.chat {
            let _ = chat.send((player, text));
        }
    }

    /// Who an announcement is about and the items behind it. None for
    /// whoever is done, who has no use for being told.
    fn news(&self, player: Player, items: Range<usize>) -> Option<(String, Vec<Found>)> {
        let room = self.room?;
        if self.store.known(room).is_ok_and(|k| k.get(&player).is_some_and(|k| k.goal)) {
            return None;
        }
        let (name, _) = self.store.slot(room, player).ok()??;
        let mut found = self.store.items(room, player, items).unwrap_or_else(|e| {
            log::error!("logic: {e}");
            Vec::new()
        });
        // Only progression opens anything, unless a world marks it wrongly.
        if found.iter().any(|f| f.progression) {
            found.retain(|f| f.progression);
        }
        Some((name, found))
    }

    fn event(&self, kind: &str, player: Player, data: &Value) {
        let Some(room) = self.room else { return };
        if let Err(e) = self.store.add_event(room, now_ms(), kind, Some(player), data) {
            log::error!("logic: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::EventQuery;
    use brigantine_ut::UtLocation;

    const ANA: Player = (0, 1);

    fn book() -> Book {
        let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let room = store.open_room("x:1", "A", 0).unwrap().id;
        store.put_slot(room, ANA, "Ana", "Clique", Some(9)).unwrap();
        let mut b = Book::new(store, Notices::off(), None);
        b.set_room(room);
        b
    }

    fn logic(ids: &[i64], glitched: &[i64]) -> SlotLogic {
        let loc = |id: &i64, glitched| UtLocation { id: *id, name: String::new(), region: String::new(), glitched, hinted: false, excluded: false };
        SlotLogic {
            ok: true,
            locations: ids.iter().map(|i| loc(i, false)).chain(glitched.iter().map(|i| loc(i, true))).collect(),
            ..Default::default()
        }
    }

    fn events(b: &Book, kind: &str) -> Vec<Value> {
        let q = EventQuery { kinds: vec![kind.into()], limit: 99, ..Default::default() };
        b.store.events(b.room.unwrap(), &q).unwrap().into_iter().map(|e| e.data).collect::<Vec<_>>()
    }

    #[test]
    fn tries_hinted_items_again_after_each_list() {
        const BEN: Player = (0, 2);
        let mut i = Inputs { hinted: [(ANA, ["Bow", "Hook"].map(String::from).into())].into(), ..Default::default() };
        // Nothing to try them with yet.
        assert_eq!(i.next_to_try(), None);
        i.lists.insert(ANA, (1, Arc::new(logic(&[1], &[]))));
        i.lists.insert(BEN, (2, Arc::new(logic(&[1], &[]))));
        assert_eq!(i.next_to_try(), Some((ANA, 1, "Bow".into())));
        i.opens.entry(ANA).or_default().insert("Bow".into(), (1, 3));
        assert_eq!(i.next_to_try(), Some((ANA, 1, "Hook".into())));
        i.opens.entry(ANA).or_default().insert("Hook".into(), (1, 0));
        assert_eq!(i.next_to_try(), None);
        assert_eq!(i.opens_json(), json!([{"team": 0, "slot": 1, "items": {"Bow": 3}}]));
        // A new list: the old count stays until it is counted again.
        i.lists.insert(ANA, (3, Arc::new(logic(&[1, 2], &[]))));
        assert_eq!(i.next_to_try(), Some((ANA, 3, "Bow".into())));
        assert_eq!(i.opens_json()[0]["items"]["Bow"], 3);
        // Not for an item that is found, or a slot with no logic any more.
        i.hinted.get_mut(&ANA).unwrap().remove("Bow");
        assert_eq!(i.opens_json(), json!([]));
        i.hinted.get_mut(&ANA).unwrap().insert("Bow".into());
        i.lists.insert(ANA, (4, Arc::new(SlotLogic::default())));
        assert_eq!((i.next_to_try(), i.opens_json()), (None, json!([])));
    }

    #[test]
    fn names_what_opened_them() {
        let mut b = book();
        let item = |index: usize, name: &str, flags: i64, from: i64| json!({"index": index, "name": name, "flags": flags, "from": from, "from_name": format!("P{from}")});
        b.tracker(ANA, false, 1, &logic(&[1], &[]));
        // Three arrive, and a fourth after the tracker read them.
        b.event("item", ANA, &json!({"list": [item(0, "Old", 1, 2), item(1, "Rock", 0, 2), item(2, "Hook", 1, 2)]}));
        b.event("item", ANA, &json!({"list": [item(3, "Bow", 1, 1), item(4, "Later", 1, 2)]}));
        b.tracker(ANA, true, 4, &logic(&[1, 2], &[]));
        b.tracker(ANA, true, 5, &logic(&[1, 2, 3], &[]));
        assert_eq!(
            events(&b, "announce"),
            [
                json!({"new": 1, "items": [{"item": "Hook", "by": "P2", "own": false}, {"item": "Bow", "by": "P1", "own": true}]}),
                json!({"new": 1, "items": [{"item": "Later", "by": "P2", "own": false}]}),
            ]
        );
    }

    #[test]
    fn announces_only_what_a_pickup_added() {
        let mut b = book();
        // The first result is only a baseline, even right after a pickup.
        b.tracker(ANA, true, 0, &logic(&[1, 2], &[]));
        // Something else changed it.
        b.tracker(ANA, false, 0, &logic(&[1, 2, 3], &[]));
        assert!(events(&b, "announce").is_empty());
        // 2 was checked, 4 and 5 are new, 6 only with a sequence break.
        b.tracker(ANA, true, 0, &logic(&[1, 3, 4, 5], &[6]));
        b.tracker(ANA, true, 0, &logic(&[1, 3, 4, 5], &[6]));
        assert_eq!(events(&b, "announce"), [json!({"new": 2, "items": []})]);
        // From sequence break to in logic counts.
        b.tracker(ANA, true, 0, &logic(&[1, 3, 4, 5, 6], &[]));
        assert_eq!(events(&b, "announce").len(), 2);
        // Counts are recorded only when they change.
        assert_eq!(events(&b, "logic").len(), 4);
        // Not once they are done.
        b.event("goal", ANA, &json!({}));
        b.tracker(ANA, true, 0, &logic(&[1, 9], &[]));
        assert_eq!(events(&b, "announce").len(), 2);
    }

    #[test]
    fn announces_go_mode_once() {
        const BEN: Player = (0, 2);
        const CAT: Player = (0, 3);
        let mut b = book();
        let room = b.room.unwrap();
        b.store.put_slot(room, BEN, "Ben", "Clique", Some(9)).unwrap();
        b.store.put_slot(room, CAT, "Cat", "Clique", Some(9)).unwrap();
        let (tx, mut chat) = mpsc::unbounded_channel();
        b.chat = Some(tx);
        let at = |ids: &[i64], goal: Option<&str>| SlotLogic { goal: goal.map(str::to_owned), ..logic(ids, &[]) };
        b.tracker(ANA, false, 0, &at(&[1], None));
        b.event("item", ANA, &json!({"list": [{"index": 0, "name": "Key", "flags": 1, "from": 2, "from_name": "Ben"}]}));
        // Not while it takes sequence breaks.
        b.tracker(ANA, true, 0, &at(&[1], Some("break")));
        assert!(events(&b, "go").is_empty());
        b.tracker(ANA, true, 1, &at(&[1, 2], Some("in")));
        assert_eq!(events(&b, "go"), [json!({"items": [{"item": "Key", "by": "Ben", "own": false}]})]);
        assert_eq!(chat.try_recv().unwrap().1, "1 new check in logic!");
        assert!(chat.try_recv().unwrap().1.starts_with("Go mode!"));
        // Lost for a while, and the relay restarting: not news again.
        b.tracker(ANA, false, 1, &at(&[1], None));
        b.room = None;
        b.set_room(room);
        b.tracker(ANA, true, 1, &at(&[1], Some("in")));
        assert_eq!(events(&b, "go").len(), 1);
        // The first result for someone may be old news.
        b.tracker(BEN, true, 0, &at(&[1], Some("in")));
        b.tracker(BEN, true, 0, &at(&[1, 2], Some("in")));
        assert_eq!(events(&b, "go").len(), 1);
        // From an app, however many report it.
        let report = |goal: Option<&str>| AppLogic { team: 0, slot: 3, in_logic: 1, breaks: 0, out: 1, goal: goal.map(str::to_owned), new: 0, items: 1 };
        b.app(room, &report(None));
        b.app(room, &report(Some("in")));
        b.app(room, &report(Some("in")));
        assert_eq!(events(&b, "go").len(), 2);
    }

    #[test]
    fn apps_fill_in_where_the_relay_cannot() {
        let mut b = book();
        let room = b.room.unwrap();
        let report = |new, items| AppLogic { team: 0, slot: 1, in_logic: 4, breaks: 0, out: 5, goal: None, new, items };
        b.tracker(ANA, false, 0, &SlotLogic { needs_yaml: true, ..Default::default() });
        b.app(room, &report(0, 1));
        b.app(room, &report(3, 2));
        // The same pickup from another app, then the next one.
        b.app(room, &report(3, 2));
        b.app(room, &report(1, 3));
        assert_eq!(events(&b, "announce"), [json!({"new": 3, "items": []}), json!({"new": 1, "items": []})]);
        assert_eq!(b.last[&ANA]["source"], "app");
        // A failure here does not hide the app's numbers; success replaces them.
        b.tracker(ANA, false, 0, &SlotLogic { needs_yaml: true, ..Default::default() });
        assert_eq!(b.last[&ANA]["source"], "app");
        b.tracker(ANA, false, 0, &logic(&[1], &[]));
        b.app(room, &report(5, 9));
        assert_eq!(b.last[&ANA]["in_logic"], 1);
        assert_eq!(events(&b, "announce").len(), 2);
        // With no logic of its own any more, the relay listens again.
        b.seen.clear();
        b.app(room, &report(0, 9));
        assert_eq!(b.last[&ANA]["source"], "app");
        // Unknown slots and other rooms are ignored.
        b.app(room, &AppLogic { slot: 7, ..report(1, 1) });
        b.app(room + 1, &report(1, 99));
        assert_eq!(events(&b, "announce").len(), 2);
    }
}
