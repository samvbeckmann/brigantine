//! One websocket connection to an Archipelago server for one slot.
//!
//! [`spawn`] starts a task that performs the handshake (RoomInfo → data
//! packages → Connect → Connected), subscribes to the slot's hints and then
//! forwards every server packet as a [`ConnEvent`]. After a successful
//! connection, dropped connections are retried with backoff.

use std::{sync::Arc, time::Duration};

use futures_util::SinkExt;
use serde::Serialize;
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};
use yawc::{CompressionLevel, Frame, OpCode, Options, TcpWebSocket, WebSocket, close::CloseCode};

use crate::{
    datapackage::DataPackageCache,
    protocol::{
        CLIENT_VERSION, ClientMessage, Connected, ITEMS_HANDLING_ALL, RoomInfo, ServerMessage,
        encode_frame, hints_key, parse_frame,
    },
};

/// Identifies one slot connection within a Brigantine session.
pub type SlotId = u32;

pub const DEFAULT_PORT: u16 = 38281;
/// Starts the error of a login the server turned down (bad slot name or
/// password), which retrying does not fix.
pub const REFUSED: &str = "connection refused";
/// The error when the address leads to a room with another seed.
pub const OTHER_ROOM: &str = "a different room is running at this address";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BACKOFF_SECS: u64 = 30;

#[derive(Debug, Clone)]
pub struct ConnectParams {
    /// As typed by the user: `host`, `host:port`, `ws://…` or `wss://…`.
    pub server: String,
    pub slot: String,
    pub password: String,
    pub uuid: String,
    /// What the login is for; the app uses [`crate::protocol::client_tags`].
    pub tags: Vec<String>,
    /// Log in only if the room has this seed. Hosts reuse ports, so an
    /// address can lead to someone else's room later.
    pub expected_seed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConnStatus {
    Connecting,
    Authenticating,
    Connected,
    Reconnecting { in_secs: u64, error: String },
    Disconnected { error: Option<String> },
}

#[derive(Debug, Clone)]
pub enum ConnEvent {
    Status(ConnStatus),
    Room(RoomInfo),
    Connected(Box<Connected>),
    Message(ServerMessage),
}

/// Controls a running connection task. Dropping it closes the connection.
#[derive(Debug)]
pub struct ConnHandle {
    commands: mpsc::UnboundedSender<ClientMessage>,
    cancel: watch::Sender<bool>,
}

impl ConnHandle {
    /// Queues a packet. Packets sent while disconnected are dropped.
    pub fn send(&self, msg: ClientMessage) {
        let _ = self.commands.send(msg);
    }

    pub fn close(&self) {
        let _ = self.cancel.send(true);
    }
}

impl Drop for ConnHandle {
    fn drop(&mut self) {
        self.close();
    }
}

/// URLs to try for what the user typed, most likely first. Without a
/// scheme, `wss` is tried before `ws` (public hosts use TLS), except for
/// local addresses.
pub fn candidate_urls(input: &str) -> Vec<String> {
    let input = input.trim().trim_end_matches('/');
    if input.starts_with("ws://") || input.starts_with("wss://") {
        return vec![input.to_owned()];
    }
    let host_port = if has_port(input) {
        input.to_owned()
    } else {
        format!("{input}:{DEFAULT_PORT}")
    };
    let local = ["localhost", "127.", "[::1]", "192.168.", "10."]
        .iter()
        .any(|p| host_port.starts_with(p));
    let (first, second) = if local { ("ws", "wss") } else { ("wss", "ws") };
    vec![
        format!("{first}://{host_port}"),
        format!("{second}://{host_port}"),
    ]
}

fn has_port(host: &str) -> bool {
    match host.rsplit_once(':') {
        Some((h, p)) => {
            !h.is_empty()
                && !h.ends_with(':')
                && p.chars().all(|c| c.is_ascii_digit())
                && !p.is_empty()
        }
        None => false,
    }
}

pub(crate) type Ws = TcpWebSocket;
/// Receives a connection's events, on the connection's task.
pub type EventSink = Arc<dyn Fn(ConnEvent) + Send + Sync>;

pub(crate) enum Failure {
    /// Worth retrying (network trouble).
    Retry(String),
    /// Retrying will not help (bad slot name, wrong password).
    Fatal(String),
}

/// `was_connected` says the slot got in on an earlier attempt, so a failure
/// is the server being away rather than a typo, and is retried.
pub fn spawn(params: ConnectParams, cache: Arc<DataPackageCache>, sink: EventSink, was_connected: bool) -> ConnHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    tokio::spawn(async move {
        let emit = |e: ConnEvent| sink(e);
        let mut ever_connected = was_connected;
        let mut backoff = 1;
        loop {
            emit(ConnEvent::Status(ConnStatus::Connecting));
            let result = tokio::select! {
                r = run_once(&params, &cache, &sink, &mut cmd_rx, &mut ever_connected) => r,
                _ = cancel_rx.wait_for(|c| *c) => Ok(()),
            };
            let error = match result {
                Ok(()) => {
                    emit(ConnEvent::Status(ConnStatus::Disconnected { error: None }));
                    return;
                }
                Err(Failure::Fatal(e)) => {
                    emit(ConnEvent::Status(ConnStatus::Disconnected {
                        error: Some(e),
                    }));
                    return;
                }
                Err(Failure::Retry(e)) if !ever_connected => {
                    // Never got in: most likely a typo, so report instead of retrying.
                    emit(ConnEvent::Status(ConnStatus::Disconnected {
                        error: Some(e),
                    }));
                    return;
                }
                Err(Failure::Retry(e)) => e,
            };
            emit(ConnEvent::Status(ConnStatus::Reconnecting {
                in_secs: backoff,
                error,
            }));
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
                _ = cancel_rx.wait_for(|c| *c) => {
                    emit(ConnEvent::Status(ConnStatus::Disconnected { error: None }));
                    return;
                }
            }
            backoff = (backoff * 2).min(MAX_BACKOFF_SECS);
        }
    });
    ConnHandle {
        commands: cmd_tx,
        cancel: cancel_tx,
    }
}

pub(crate) async fn open(server: &str) -> Result<Ws, Failure> {
    let mut last = String::from("no address to connect to");
    for url in candidate_urls(server) {
        let Ok(parsed) = url.parse::<url::Url>() else {
            last = format!("{url}: not a valid address");
            continue;
        };
        // permessage-deflate: Archipelago servers compress, and warn clients
        // that cannot.
        let options = Options::default().with_compression_level(CompressionLevel::default());
        match timeout(CONNECT_TIMEOUT, WebSocket::connect(parsed).with_options(options)).await {
            Ok(Ok(ws)) => return Ok(ws),
            Ok(Err(e)) => last = format!("{url}: {e}"),
            Err(_) => last = format!("{url}: timed out"),
        }
    }
    Err(Failure::Retry(last))
}

pub(crate) async fn send(ws: &mut Ws, msgs: &[ClientMessage]) -> Result<(), Failure> {
    ws.send(Frame::text(encode_frame(msgs)))
        .await
        .map_err(|e| Failure::Retry(format!("send failed: {e}")))
}

/// Reads the next frame's packets. Unparseable packets are logged and skipped.
pub(crate) async fn recv(ws: &mut Ws) -> Result<Vec<ServerMessage>, Failure> {
    loop {
        let frame = match ws.next_frame().await {
            Ok(f) => f,
            Err(e) => return Err(Failure::Retry(format!("connection lost: {e}"))),
        };
        match frame.opcode() {
            OpCode::Text => match parse_frame(frame.as_str()) {
                Ok(msgs) => {
                    return Ok(msgs
                        .into_iter()
                        .filter_map(|m| m.map_err(|e| log::warn!("skipping bad packet: {e}")).ok())
                        .collect());
                }
                Err(e) => log::warn!("skipping bad frame: {e}"),
            },
            OpCode::Close => {
                let why = frame.close_reason().ok().flatten().filter(|r| !r.is_empty()).map(str::to_owned);
                return Err(Failure::Retry(
                    why.unwrap_or_else(|| "connection closed by server".into()),
                ));
            }
            _ => {} // ping/pong handled by yawc
        }
    }
}

async fn run_once(
    params: &ConnectParams,
    cache: &DataPackageCache,
    sink: &EventSink,
    commands: &mut mpsc::UnboundedReceiver<ClientMessage>,
    ever_connected: &mut bool,
) -> Result<(), Failure> {
    let emit = |e: ConnEvent| sink(e);
    let mut ws = open(&params.server).await?;

    let (connected, rest) = timeout(HANDSHAKE_TIMEOUT, handshake(&mut ws, params, cache, &emit))
        .await
        .map_err(|_| Failure::Retry("server did not finish the handshake".into()))??;
    *ever_connected = true;
    let key = hints_key(connected.team, connected.slot);
    emit(ConnEvent::Connected(Box::new(connected)));
    emit(ConnEvent::Status(ConnStatus::Connected));
    for m in rest {
        emit(ConnEvent::Message(m));
    }
    send(
        &mut ws,
        &[
            ClientMessage::SetNotify {
                keys: vec![key.clone()],
            },
            ClientMessage::Get { keys: vec![key] },
        ],
    )
    .await?;

    loop {
        tokio::select! {
            msgs = recv(&mut ws) => {
                for m in msgs? {
                    emit(ConnEvent::Message(m));
                }
            }
            cmd = commands.recv() => match cmd {
                Some(msg) => send(&mut ws, &[msg]).await?,
                None => {
                    let _ = ws.send(Frame::close(CloseCode::Normal, b"")).await;
                    let _ = ws.close().await;
                    return Ok(());
                }
            }
        }
    }
}

async fn handshake(
    ws: &mut Ws,
    params: &ConnectParams,
    cache: &DataPackageCache,
    emit: &impl Fn(ConnEvent),
) -> Result<(Connected, Vec<ServerMessage>), Failure> {
    // 1. RoomInfo
    let room = loop {
        if let Some(r) = recv(ws).await?.into_iter().find_map(|m| match m {
            ServerMessage::RoomInfo(r) => Some(r),
            _ => None,
        }) {
            break r;
        }
    };

    if params.expected_seed.as_ref().is_some_and(|s| *s != room.seed_name) {
        return Err(Failure::Fatal(OTHER_ROOM.into()));
    }

    // 2. Data packages for games not cached at the announced checksum.
    let missing = cache.missing(&room.games, &room.datapackage_checksums);
    if !missing.is_empty() {
        send(ws, &[ClientMessage::GetDataPackage { games: missing }]).await?;
        'wait: loop {
            for m in recv(ws).await? {
                if let ServerMessage::DataPackage { data } = m {
                    for (game, d) in &data.games {
                        cache.insert(game, d);
                    }
                    break 'wait;
                }
            }
        }
    }
    emit(ConnEvent::Room(room));

    // 3. Connect
    send(
        ws,
        &[ClientMessage::Connect {
            password: params.password.clone(),
            game: String::new(),
            name: params.slot.clone(),
            uuid: params.uuid.clone(),
            version: CLIENT_VERSION,
            items_handling: ITEMS_HANDLING_ALL,
            tags: params.tags.clone(),
            slot_data: true,
        }],
    )
    .await?;
    emit(ConnEvent::Status(ConnStatus::Authenticating));

    // 4. Connected or refused. Anything else arriving meanwhile is passed on.
    // The server sends the received items in the same frame as Connected, so
    // what follows Connected there is returned to be applied after it.
    loop {
        let mut msgs = recv(ws).await?.into_iter();
        while let Some(m) = msgs.next() {
            match m {
                ServerMessage::Connected(c) => return Ok((c, msgs.collect())),
                ServerMessage::ConnectionRefused { errors } => {
                    return Err(Failure::Fatal(refusal_text(&errors, &params.slot)));
                }
                other => emit(ConnEvent::Message(other)),
            }
        }
    }
}

pub(crate) fn refusal_text(errors: &[String], slot: &str) -> String {
    let reasons: Vec<String> = errors
        .iter()
        .map(|e| match e.as_str() {
            "InvalidSlot" => format!("no slot named \"{slot}\" in this room"),
            "InvalidPassword" => "wrong or missing password".into(),
            "IncompatibleVersion" => "the server needs a newer client version".into(),
            "InvalidGame" => "game mismatch".into(),
            other => other.to_owned(),
        })
        .collect();
    if reasons.is_empty() {
        REFUSED.into()
    } else {
        format!("{REFUSED}: {}", reasons.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_urls_add_port_and_scheme() {
        assert_eq!(
            candidate_urls("archipelago.gg:38281"),
            vec!["wss://archipelago.gg:38281", "ws://archipelago.gg:38281"]
        );
        assert_eq!(
            candidate_urls(" archipelago.gg "),
            vec!["wss://archipelago.gg:38281", "ws://archipelago.gg:38281"]
        );
        assert_eq!(
            candidate_urls("localhost:5000"),
            vec!["ws://localhost:5000", "wss://localhost:5000"]
        );
        assert_eq!(
            candidate_urls("ws://example.com:1/"),
            vec!["ws://example.com:1"]
        );
    }

    #[test]
    fn refusal_reasons_are_readable() {
        assert_eq!(
            refusal_text(&["InvalidSlot".into()], "Mal"),
            "connection refused: no slot named \"Mal\" in this room"
        );
        assert_eq!(refusal_text(&[], "x"), "connection refused");
    }
}
