//! Runs the worker for whichever room the settings name, and starts it over
//! when they change.

use tokio::sync::watch;

use crate::settings::{ROOM, RoomSettings};
use crate::source::Source;
use crate::worker::{Status, Worker, now_ms};

/// Tells the supervisor to read the room's settings again.
#[derive(Clone)]
pub struct Control(watch::Sender<u64>);

impl Control {
    pub fn new() -> (Self, watch::Receiver<u64>) {
        let (tx, rx) = watch::channel(0);
        (Self(tx), rx)
    }

    /// Ends the current visit and starts over from the settings.
    pub fn restart(&self) {
        self.0.send_modify(|n| *n += 1);
    }
}

/// Runs until `quit`. What only a person can fix (a wrong password, a room
/// that is gone) shows as the status until the settings change.
pub async fn supervise(mut worker: Worker, mut orders: watch::Receiver<u64>, mut quit: watch::Receiver<bool>) -> Result<(), String> {
    let db = |e: rusqlite::Error| format!("history database: {e}");
    while !*quit.borrow() {
        orders.mark_unchanged();
        let room: Option<RoomSettings> = worker.store.get(ROOM).map_err(db)?.flatten();
        let status = match room {
            None => {
                worker.store.archive_except(None, now_ms()).map_err(db)?;
                Status::Idle
            }
            Some(r) if r.paused => Status::Paused,
            Some(r) => match Source::new(&r.address, r.slot.as_deref()) {
                Err(error) => Status::Failed { error },
                Ok(source) => {
                    worker.store.archive_except(Some(&source.key()), now_ms()).map_err(db)?;
                    worker.source = source;
                    worker.password = r.password;
                    let (stop_tx, stop) = watch::channel(false);
                    worker.stop = stop;
                    worker.status.send_replace(Status::Connecting);
                    let result = {
                        let run = worker.run();
                        tokio::pin!(run);
                        tokio::select! {
                            r = &mut run => r,
                            _ = orders.changed() => { stop_tx.send_replace(true); run.await }
                            _ = quit.wait_for(|q| *q) => { stop_tx.send_replace(true); run.await }
                        }
                    };
                    match result {
                        Ok(()) => continue,
                        Err(error) => {
                            log::error!("{error}");
                            Status::Failed { error }
                        }
                    }
                }
            },
        };
        worker.status.send_replace(status);
        tokio::select! {
            _ = orders.changed() => {}
            _ = quit.wait_for(|q| *q) => {}
        }
    }
    Ok(())
}
