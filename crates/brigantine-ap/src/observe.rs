//! Read-only tracker logins to other players' slots, for their progress.
//!
//! Archipelago tells a client only its own slot's checks. To show everyone's
//! progress on a server with no web tracker, Brigantine signs in to each
//! other slot as a tracker (tags `Tracker`, no items, no slot data), counts
//! its checked and missing locations from `Connected`, and follows
//! `RoomUpdate`s. The server announces each login once. Slots with a
//! password refuse the login, which is reported and not retried.

use std::{collections::HashSet, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::{sync::watch, time::timeout};

use crate::{
    connection::{Failure, Ws, open, recv, refusal_text, send},
    protocol::{CLIENT_VERSION, ClientMessage, ServerMessage, observer_tags},
};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BACKOFF_SECS: u64 = 60;

/// One other slot's progress, or why it cannot be read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub team: i64,
    pub slot: i64,
    pub checked: usize,
    pub total: usize,
    /// Set when the login failed; the counts are then the last known.
    pub error: Option<String>,
}

pub type ProgressSink = Arc<dyn Fn(Progress) + Send + Sync>;

/// Stops the login when dropped.
#[derive(Debug)]
pub struct ObserveHandle {
    cancel: watch::Sender<bool>,
}

impl Drop for ObserveHandle {
    fn drop(&mut self) {
        let _ = self.cancel.send(true);
    }
}

pub fn observe(server: String, team: i64, slot: i64, name: String, uuid: String, sink: ProgressSink) -> ObserveHandle {
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    tokio::spawn(async move {
        let mut last = Progress { team, slot, checked: 0, total: 0, error: None };
        let mut backoff = 2;
        loop {
            let result = tokio::select! {
                r = run_once(&server, &name, &uuid, &mut last, &sink) => r,
                _ = cancel_rx.wait_for(|c| *c) => return,
            };
            let Err(failure) = result else { return };
            let (error, fatal) = match failure {
                Failure::Fatal(e) => (e, true),
                Failure::Retry(e) => (e, false),
            };
            last.error = Some(error);
            sink(last.clone());
            if fatal {
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
                _ = cancel_rx.wait_for(|c| *c) => return,
            }
            backoff = (backoff * 2).min(MAX_BACKOFF_SECS);
        }
    });
    ObserveHandle { cancel: cancel_tx }
}

async fn run_once(server: &str, name: &str, uuid: &str, last: &mut Progress, sink: &ProgressSink) -> Result<(), Failure> {
    let mut ws = open(server).await?;
    let mut checked = timeout(HANDSHAKE_TIMEOUT, login(&mut ws, name, uuid, last))
        .await
        .map_err(|_| Failure::Retry("server did not finish the handshake".into()))??;
    last.error = None;
    sink(last.clone());
    loop {
        let mut changed = false;
        for m in recv(&mut ws).await? {
            if let ServerMessage::RoomUpdate(u) = m {
                for l in u.checked_locations.unwrap_or_default() {
                    changed |= checked.insert(l);
                }
            }
        }
        if changed {
            last.checked = checked.len();
            sink(last.clone());
        }
    }
}

/// Signs in; returns the checked locations, with `last` holding the counts.
async fn login(ws: &mut Ws, name: &str, uuid: &str, last: &mut Progress) -> Result<HashSet<i64>, Failure> {
    // RoomInfo comes first; nothing in it is needed here.
    while !recv(ws).await?.iter().any(|m| matches!(m, ServerMessage::RoomInfo(_))) {}
    send(
        ws,
        &[ClientMessage::Connect {
            password: String::new(),
            game: String::new(),
            name: name.to_owned(),
            uuid: uuid.to_owned(),
            version: CLIENT_VERSION,
            items_handling: 0,
            tags: observer_tags(),
            slot_data: false,
        }],
    )
    .await?;
    loop {
        for m in recv(ws).await? {
            match m {
                ServerMessage::Connected(c) => {
                    let checked: HashSet<i64> = c.checked_locations.into_iter().collect();
                    last.checked = checked.len();
                    last.total = checked.len() + c.missing_locations.len();
                    return Ok(checked);
                }
                ServerMessage::ConnectionRefused { errors } => return Err(Failure::Fatal(refusal_text(&errors, name))),
                _ => {}
            }
        }
    }
}
