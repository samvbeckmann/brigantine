//! Starts the bridge against an Archipelago install, waits for it, and
//! reports what it found. Tracks no slots and never connects to a server.
//!
//!     cargo run -p brigantine-ut --example bridge_check -- [ARCHIPELAGO_DIR]
//!
//! Set BRIGANTINE_PYTHON to choose the Python for a source checkout.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use brigantine_ap::{SlotId, UtInput};
use brigantine_ut::{Host, RunState, UtManager, UtSnapshot};

struct CheckHost {
    dir: String,
    tx: mpsc::Sender<UtSnapshot>,
}

impl Host for CheckHost {
    fn archipelago_dir(&self) -> String {
        self.dir.clone()
    }
    fn ut_input(&self, _slot: SlotId) -> Option<UtInput> {
        None
    }
    fn connected_slots(&self) -> Vec<SlotId> {
        Vec::new()
    }
    fn watch_key(&self, _slot: SlotId, _key: &str) {}
    fn changed(&self, snapshot: &UtSnapshot) {
        let _ = self.tx.send(snapshot.clone());
    }
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_default();
    let (tx, rx) = mpsc::channel();
    let ut = UtManager::new();
    ut.start_worker(Arc::new(CheckHost { dir, tx }));
    ut.start();
    let status = loop {
        match rx.recv_timeout(Duration::from_secs(150)) {
            Ok(s) if matches!(s.status.state, RunState::Ready | RunState::Failed) => break s.status,
            Ok(s) if s.status.state == RunState::Stopped && s.status.ap_dir.is_some() && !s.status.ut_installed => break s.status,
            Ok(_) => continue,
            Err(_) => {
                eprintln!("no answer in time");
                std::process::exit(2);
            }
        }
    };
    println!("{}", serde_json::to_string_pretty(&status).unwrap());
    ut.stop();
    std::thread::sleep(Duration::from_millis(800));
    std::process::exit(if status.state == RunState::Ready { 0 } else { 1 });
}
