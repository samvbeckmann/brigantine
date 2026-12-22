//! Brigantine Relay: stays connected to one Archipelago room and records
//! its history. See `docs/RELAY.md`.
//!
//! ```text
//! brigantine-relay CONFIG          follow the room until stopped
//! brigantine-relay CONFIG stats    print what is recorded
//! brigantine-relay CONFIG link     make a new link to the room for Brigantine
//! ```

mod api;
mod config;
mod discord;
mod logic;
mod recorder;
mod source;
mod store;
mod worker;

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use brigantine_ap::DataPackageCache;
use tokio::sync::watch;

use config::Config;
use source::Source;
use store::Store;
use worker::{Status, Worker};

#[tokio::main]
async fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [config] => follow(Path::new(config)).await,
        [config, "stats"] => stats(Path::new(config)),
        [config, "link"] => link(Path::new(config)),
        _ => Err("usage: brigantine-relay CONFIG [stats | link]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn open(config: &Config) -> Result<Store, String> {
    std::fs::create_dir_all(&config.data_dir).map_err(|e| format!("{}: {e}", config.data_dir.display()))?;
    let path = config.data_dir.join("relay.sqlite");
    Store::open(&path).map_err(|e| format!("{}: {e}", path.display()))
}

async fn follow(path: &Path) -> Result<(), String> {
    let config = Config::load(path)?;
    let source = Source::new(&config.room)?;
    let mut store = open(&config)?;
    let (added, events) = watch::channel(0);
    store.added = Some(added);
    let (status, status_rx) = watch::channel(Status::Connecting);
    let notices = discord::start(config.discord.clone(), &config.server.public_url)?;
    let (chat_tx, chat) = tokio::sync::mpsc::unbounded_channel();
    let mut logic_store = open(&config)?;
    logic_store.added = store.added.clone();
    let logic = logic::start(&config.logic, logic_store, notices.clone(), config.logic.chat.then_some(chat_tx));
    let api = api::Api::new(open(&config)?, events, status_rx, logic.clone());
    let listener = tokio::net::TcpListener::bind(&config.server.listen)
        .await
        .map_err(|e| format!("cannot listen on {}: {e}", config.server.listen))?;
    log::info!("listening on {}", config.server.listen);
    let (stop_tx, stop) = watch::channel(false);
    tokio::spawn(async move {
        stop_signal().await;
        log::info!("stopping");
        let _ = stop_tx.send(true);
    });
    let cache = Arc::new(DataPackageCache::new(config.data_dir.join("datapackages")));
    let worker = Worker { status, store, source, password: config.room.password, cache, stop, logic: logic.clone(), notices, chat };
    // Stopping the worker ends the process, and with it the API.
    let result = tokio::select! {
        r = worker.run() => r,
        r = axum::serve(listener, api.router()) => r.map_err(|e| format!("API: {e}")),
    };
    logic.shut_down().await;
    result
}

/// Ctrl+C, or the terminate signal containers are stopped with.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Makes a new read token for the room; only its hash is kept.
fn link(path: &Path) -> Result<(), String> {
    let config = Config::load(path)?;
    let store = open(&config)?;
    let db = |e: rusqlite::Error| e.to_string();
    let room = store.active_room().map_err(db)?.ok_or("no room yet: run the relay until it has connected once")?;
    let token = api::new_token()?;
    store.set_token(room.id, &api::hash(&token)).map_err(db)?;
    println!("{}/r/{}#{token}", config.server.public_url.trim_end_matches('/'), room.id);
    eprintln!("Paste this link into Brigantine, under Options > Relay. Earlier links to this room no longer work.");
    Ok(())
}

fn stats(path: &Path) -> Result<(), String> {
    let store = open(&Config::load(path)?)?;
    let db = |e: rusqlite::Error| e.to_string();
    let Some(room) = store.active_room().map_err(db)? else {
        println!("Nothing recorded yet.");
        return Ok(());
    };
    println!("{} (seed {})", room.source, room.seed);
    println!("{:<20} {:<24} {:>11} {:>6} {:>7}  last check", "player", "game", "checks", "items", "deaths");
    for p in store.stats(room.id).map_err(db)? {
        let checks = format!("{}/{}", p.checks, p.total.map_or("?".into(), |t| t.to_string()));
        let last = p.last_check.map_or("-".into(), |t| {
            let mins = (worker::now_ms() - t) / 60_000;
            if mins < 60 { format!("{mins} min ago") } else { format!("{} h {} min ago", mins / 60, mins % 60) }
        });
        let goal = if p.goal { "  goal!" } else { "" };
        println!("{:<20} {:<24} {:>11} {:>6} {:>7}  {last}{goal}", p.name, p.game, checks, p.items, p.deaths);
    }
    let counts = store.counts(room.id).map_err(db)?;
    println!("events: {}", counts.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "));
    Ok(())
}
