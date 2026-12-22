//! Where the room is: a fixed server address, or a web host's room page.
//!
//! A web host stops a room after its timeout (2 hours on archipelago.gg)
//! without a check, even with trackers connected, and may start it again on
//! another port. Its room status API gives the current port and the last
//! activity, and reading it does not start the room; opening the room's
//! page does. The relay only reads the API: while a room sleeps nobody is
//! playing, so it waits for a player to wake it.

use std::time::{Duration, SystemTime};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Server { address: String, slot: String },
    Page { base: String, host: String, id: String, slot: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The server to connect to, and a slot to log in with first.
    At { server: String, slot: String },
    Sleeping,
}

#[derive(Debug)]
pub enum LookupError {
    Retry(String),
    Fatal(String),
}

impl Source {
    pub fn new(address: &str, slot: Option<&str>) -> Result<Self, String> {
        let address = address.trim().trim_end_matches('/');
        let slot = slot.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let Some((scheme, rest)) = address.split_once("://").filter(|(s, _)| matches!(*s, "http" | "https")) else {
            if address.is_empty() {
                return Err("the room's address is empty".into());
            }
            let slot = slot.ok_or("a server address needs a slot name to log in with first")?;
            return Ok(Self::Server { address: address.to_owned(), slot });
        };
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let id = path
            .strip_prefix("room/")
            .map(|p| p.split(['/', '?', '#']).next().unwrap_or(""))
            .filter(|id| !id.is_empty())
            .ok_or("the room address must look like https://archipelago.gg/room/…")?;
        let host = authority.split(':').next().unwrap_or(authority);
        Ok(Self::Page { base: format!("{scheme}://{authority}"), host: host.to_owned(), id: id.to_owned(), slot })
    }

    /// Names the room in the database.
    pub fn key(&self) -> String {
        match self {
            Self::Server { address, .. } => address.clone(),
            Self::Page { base, id, .. } => format!("{base}/room/{id}"),
        }
    }

    /// Whether the address always means the same room. A server address can
    /// host a new game later; a room page cannot.
    pub fn is_page(&self) -> bool {
        matches!(self, Self::Page { .. })
    }

    /// Who plays in the room and whether it is awake, before following it.
    /// Only a room page can tell.
    pub async fn preview(&self) -> Result<Value, String> {
        let Self::Page { base, host, id, slot } = self else { return Ok(Value::Null) };
        let url = format!("{base}/api/room_status/{id}");
        let (LookupError::Retry(e) | LookupError::Fatal(e)) =
            match tokio::task::spawn_blocking(move || get(&url)).await.map_err(|e| e.to_string())? {
                Ok(status) => {
                    let asleep = matches!(read_status(&status, host, slot.as_deref(), SystemTime::now()), Ok(Target::Sleeping));
                    let players: Vec<_> = status["players"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| serde_json::json!({"name": p[0], "game": p[1]}))
                        .collect();
                    return Ok(serde_json::json!({"asleep": asleep, "players": players}));
                }
                Err(e) => e,
            };
        Err(e)
    }

    pub async fn locate(&self) -> Result<Target, LookupError> {
        match self {
            Self::Server { address, slot } => Ok(Target::At { server: address.clone(), slot: slot.clone() }),
            Self::Page { base, host, id, slot } => {
                let url = format!("{base}/api/room_status/{id}");
                let status = tokio::task::spawn_blocking(move || get(&url))
                    .await
                    .map_err(|e| LookupError::Retry(e.to_string()))??;
                read_status(&status, host, slot.as_deref(), SystemTime::now())
            }
        }
    }
}

fn get(url: &str) -> Result<Value, LookupError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(concat!("BrigantineRelay/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => LookupError::Fatal("the web host does not know that room".into()),
        e => LookupError::Retry(format!("could not reach the web host: {e}")),
    })?;
    resp.body_mut()
        .read_json()
        .map_err(|e| LookupError::Retry(format!("the web host sent something unexpected: {e}")))
}

fn read_status(status: &Value, host: &str, slot: Option<&str>, now: SystemTime) -> Result<Target, LookupError> {
    let last_activity = status["last_activity"].as_str().and_then(|s| httpdate::parse_http_date(s).ok());
    let timeout = Duration::from_secs(status["timeout"].as_u64().unwrap_or(2 * 60 * 60));
    // An unreadable time counts as awake: connecting then settles it.
    let asleep = last_activity.is_some_and(|t| now.duration_since(t).is_ok_and(|idle| idle > timeout));
    // 0 before the first start; -1 after the server failed to start.
    let port = status["last_port"].as_u64().filter(|p| (1..=65535).contains(p));
    let (false, Some(port)) = (asleep, port) else { return Ok(Target::Sleeping) };
    let slot = slot
        .or_else(|| status["players"][0][0].as_str())
        .ok_or_else(|| LookupError::Fatal("the room lists no players; give a slot name with the address".into()))?;
    Ok(Target::At { server: format!("{host}:{port}"), slot: slot.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn source(address: &str, slot: Option<&str>) -> Result<Source, String> {
        Source::new(address, slot)
    }

    #[test]
    fn reads_addresses() {
        assert_eq!(
            source("https://archipelago.gg/room/AbC-1_x/", None).unwrap(),
            Source::Page {
                base: "https://archipelago.gg".into(),
                host: "archipelago.gg".into(),
                id: "AbC-1_x".into(),
                slot: None
            }
        );
        assert_eq!(
            source("localhost:38281", Some("Ana")).unwrap(),
            Source::Server { address: "localhost:38281".into(), slot: "Ana".into() }
        );
        assert!(source("localhost:38281", None).is_err());
        assert!(source("https://archipelago.gg/tracker/x", None).is_err());
        assert!(source("", Some("Ana")).is_err());
    }

    #[test]
    fn tells_awake_from_asleep() {
        let at = |s: &str| httpdate::parse_http_date(s).unwrap();
        let status = json!({
            "last_activity": "Sun, 20 Dec 2026 10:00:00 GMT", "timeout": 7200, "last_port": 50123,
            "players": [["Ana", "Clique"], ["Bo", "Clique"]],
        });
        let awake = Target::At { server: "archipelago.gg:50123".into(), slot: "Ana".into() };
        let read = |status: &Value, slot, now| read_status(status, "archipelago.gg", slot, at(now)).unwrap();
        assert_eq!(read(&status, None, "Sun, 20 Dec 2026 11:59:00 GMT"), awake);
        assert_eq!(read(&status, None, "Sun, 20 Dec 2026 12:01:00 GMT"), Target::Sleeping);
        assert!(matches!(read(&status, Some("Bo"), "Sun, 20 Dec 2026 10:01:00 GMT"), Target::At { slot, .. } if slot == "Bo"));
        // The server failed to start.
        let mut failed = status.clone();
        failed["last_port"] = json!(-1);
        assert_eq!(read(&failed, None, "Sun, 20 Dec 2026 10:01:00 GMT"), Target::Sleeping);
    }
}
