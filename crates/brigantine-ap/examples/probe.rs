//! Connects one or more slots to a server and prints the session's UI events.
//!
//! ```text
//! cargo run -p brigantine-ap --example probe -- localhost:38281 SlotA [SlotB …] [--say TEXT] [--secs N]
//! ```

use std::{sync::Arc, time::Duration};

use brigantine_ap::{
    ConnectParams, DataPackageCache, Session, UiEvent, connection, protocol::{ClientMessage, client_tags},
    session::Part,
};
use tokio::sync::mpsc;

fn plain(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|p| match p {
            Part::Text { text }
            | Part::Player { text, .. }
            | Part::Item { text, .. }
            | Part::Location { text }
            | Part::Entrance { text }
            | Part::Color { text, .. }
            | Part::HintStatus { text, .. } => text.as_str(),
        })
        .collect()
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let server = args
        .next()
        .expect("usage: probe SERVER SLOT… [--say TEXT] [--secs N]");
    let (mut slots, mut say, mut secs) = (Vec::new(), None, 8u64);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--say" => say = args.next(),
            "--secs" => secs = args.next().and_then(|s| s.parse().ok()).unwrap_or(secs),
            _ => slots.push(a),
        }
    }

    let cache = Arc::new(DataPackageCache::in_memory());
    let mut session = Session::new(cache.clone());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut handles = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let id = i as u32 + 1;
        session.add_slot(id, slot, true);
        let params = ConnectParams {
            server: server.clone(),
            slot: slot.clone(),
            password: String::new(),
            uuid: "brigantine-probe".into(),
            tags: client_tags(),
            expected_seed: None,
        };
        let tx = tx.clone();
        let sink: connection::EventSink = Arc::new(move |e| {
            let _ = tx.send((id, e));
        });
        handles.push(connection::spawn(params, cache.clone(), sink, false));
    }

    let deadline = tokio::time::sleep(Duration::from_secs(secs));
    tokio::pin!(deadline);
    let mut said = false;
    loop {
        tokio::select! {
            Some((id, ev)) = rx.recv() => {
                let applied = session.apply(id, ev);
                for (slot, msg) in applied.outgoing {
                    handles[slot as usize - 1].send(msg);
                }
                for ui in applied.ui {
                    match ui {
                        UiEvent::Message { entry: m } => println!("[{:?}{}] {}", m.kind, if m.personal { "*" } else { "" }, plain(&m.parts)),
                        UiEvent::Slot(s) => {
                            println!("SLOT {} {:?} game={:?} {}/{} hint_points={}", s.name, s.status, s.game, s.checked, s.total, s.hint_points);
                            if matches!(s.status, connection::ConnStatus::Connected) && !said {
                                if let Some(text) = &say {
                                    handles[s.id as usize - 1].send(ClientMessage::Say { text: text.clone() });
                                    said = true;
                                }
                            }
                        }
                        UiEvent::Room(r) => println!("ROOM seed={} server={:?} players={}", r.seed, r.server_version, r.players.len()),
                        UiEvent::Hints { slot, hints } => {
                            println!("HINTS slot {slot}: {}", hints.len());
                            for h in hints.iter().take(5) {
                                println!("   {} for {} at {} ({}) status={}", h.item, h.receiving, h.location, h.finding, h.status);
                            }
                        }
                        UiEvent::Received { slot, items, reset } => {
                            println!("RECEIVED slot {slot}: {} items (reset={reset})", items.len());
                            for it in items.iter().take(3) {
                                println!("   #{} {} from {} at {}", it.index, it.item, it.sender, it.location);
                            }
                        }
                        UiEvent::SlotRemoved { .. } => {}
                    }
                }
            }
            _ = &mut deadline => break,
        }
    }
    for h in &handles {
        h.close();
    }
    let snap = session.snapshot();
    println!(
        "SNAPSHOT: {} log entries, {} slots",
        snap.log.len(),
        snap.slots.len()
    );
}
