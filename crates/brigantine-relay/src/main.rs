//! Brigantine Relay: stays connected to one Archipelago room and records
//! its history. See `docs/RELAY.md`.
//!
//! ```text
//! brigantine-relay CONFIG          follow the room until stopped
//! brigantine-relay CONFIG stats    print what is recorded
//! brigantine-relay CONFIG link     make a new link to the room for Brigantine
//! brigantine-relay CONFIG admin    make a link that sets a new admin password
//! brigantine-relay CONFIG backup FILE  copy the database, also while running
//! ```

mod admin;
mod api;
mod config;
mod control;
mod discord;
mod logic;
mod logs;
mod recorder;
mod settings;
mod source;
mod store;
mod worker;

use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use brigantine_ap::DataPackageCache;
use tokio::sync::watch;

use admin::Admin;
use config::Config;
use control::Control;
use settings::Live;
use source::Source;
use store::Store;
use worker::{Status, Worker};

#[tokio::main]
async fn main() -> ExitCode {
    logs::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [config] => follow(Path::new(config)).await,
        [config, "stats"] => stats(Path::new(config)),
        [config, "link"] => link(Path::new(config)),
        [config, "admin"] => new_admin(Path::new(config)),
        [config, "backup", file] => backup(Path::new(config), Path::new(file)),
        _ => Err("usage: brigantine-relay CONFIG [stats | link | admin | backup FILE]".into()),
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
    let db = |e: rusqlite::Error| format!("history database: {e}");
    let mut store = open(&config)?;
    let live = Live::load(&store, &config).map_err(db)?;
    let public_url = config.server.public_url.clone();
    let env_password: Option<Arc<str>> =
        std::env::var("BRIGANTINE_ADMIN_PASSWORD").ok().filter(|p| !p.is_empty()).map(Into::into);
    if env_password.is_none() && !admin::has_password(&store).map_err(db)? {
        // Printed, not logged: the log also shows on the admin page.
        println!("Choose the admin page's password here: {}", admin::setup_link(&store, &public_url)?);
    }

    let (added, events) = watch::channel(0);
    store.added = Some(added);
    let (status, status_rx) = watch::channel(Status::Connecting);
    let (online, online_rx) = watch::channel(HashSet::new());
    let notices = discord::start(live.clone(), open(&config)?, &public_url);
    let (chat_tx, chat) = tokio::sync::mpsc::unbounded_channel();
    let mut logic_store = open(&config)?;
    logic_store.added = store.added.clone();
    let logic = logic::start(&config.logic, logic_store, notices.clone(), chat_tx);
    let mut api_store = open(&config)?;
    api_store.added = store.added.clone();
    let (control, orders) = Control::new();
    let admin = Admin {
        api: api::Api::new(api_store, events, status_rx, logic.clone()),
        control,
        live: live.clone(),
        logic: logic.clone(),
        online: online_rx,
        public_url: public_url.clone(),
        env_password,
        tries: Arc::new(tokio::sync::Semaphore::new(4)),
    };
    let listener = tokio::net::TcpListener::bind(&config.server.listen)
        .await
        .map_err(|e| format!("cannot listen on {}: {e}", config.server.listen))?;
    log::info!("listening on {}; the admin page is {}/admin", config.server.listen, public_url.trim_end_matches('/'));
    let (quit_tx, quit) = watch::channel(false);
    tokio::spawn(async move {
        stop_signal().await;
        log::info!("stopping");
        let _ = quit_tx.send(true);
    });
    tokio::spawn(tidy(open(&config)?, live.clone()));
    let worker = Worker {
        status,
        online,
        live,
        store,
        // Both come from the settings, for each visit.
        source: Source::Server { address: String::new(), slot: String::new() },
        password: String::new(),
        cache: Arc::new(DataPackageCache::new(config.data_dir.join("datapackages"))),
        stop: quit.clone(),
        logic: logic.clone(),
        notices,
        chat,
    };
    // Stopping the worker ends the process, and with it the API.
    let result = tokio::select! {
        r = control::supervise(worker, orders, quit) => r,
        r = axum::serve(listener, admin.router()) => r.map_err(|e| format!("API: {e}")),
    };
    logic.shut_down().await;
    result
}

/// Deletes the details of rooms archived long enough ago; their graphs stay.
async fn tidy(mut store: Store, live: Live) {
    let mut hourly = tokio::time::interval(Duration::from_secs(60 * 60));
    loop {
        hourly.tick().await;
        let days = i64::from(live.get().keep_days);
        if days == 0 {
            continue;
        }
        match store.trim_archived_before(worker::now_ms() - days * 24 * 60 * 60 * 1000, worker::now_ms()) {
            Ok(0) => {}
            Ok(n) => log::info!("trimmed {n} rooms archived more than {days} days ago to their graphs"),
            Err(e) => log::error!("could not trim old rooms: {e}"),
        }
    }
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
    store.set_token(room.id, &api::hash(&token), &token).map_err(db)?;
    println!("{}/r/{}#{token}", config.server.public_url.trim_end_matches('/'), room.id);
    eprintln!("Paste this link into Brigantine, under Room in the top bar. Earlier links to this room no longer work.");
    Ok(())
}

/// Makes a link that sets the admin password, also over a forgotten one.
fn new_admin(path: &Path) -> Result<(), String> {
    let config = Config::load(path)?;
    println!("{}", admin::setup_link(&open(&config)?, &config.server.public_url)?);
    eprintln!("Open this link within a day to choose the admin password. It works once.");
    Ok(())
}

/// Copies the database to `file`, replacing an earlier copy there.
fn backup(path: &Path, file: &Path) -> Result<(), String> {
    let store = open(&Config::load(path)?)?;
    let part = file.with_extension("part");
    let _ = std::fs::remove_file(&part);
    store.copy_to(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, file).map_err(|e| format!("{}: {e}", file.display()))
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
