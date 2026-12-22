//! Posts to a Discord channel through a webhook.
//!
//! Notices a couple of seconds apart share one message, which keeps within
//! Discord's limits. A post can only tag the people it means to: names come
//! from the game, so they are escaped and `allowed_mentions` lists the ids.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::config::DiscordConfig;

const GATHER: Duration = Duration::from_secs(2);
/// Discord allows 2000 characters.
const MAX_LEN: usize = 1900;
const ATTEMPTS: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Logic { name: String, new: usize },
    Goal { name: String, game: String },
    /// Everyone has reached their goal.
    Finished,
}

/// Where notices go; nowhere when Discord is not set up.
#[derive(Clone)]
pub struct Notices(Option<mpsc::UnboundedSender<Notice>>);

impl Notices {
    #[cfg(test)]
    pub fn off() -> Self {
        Self(None)
    }

    pub fn send(&self, n: Notice) {
        if let Some(tx) = &self.0 {
            let _ = tx.send(n);
        }
    }
}

pub fn start(config: Option<DiscordConfig>, public_url: &str) -> Result<Notices, String> {
    let Some(config) = config else { return Ok(Notices(None)) };
    check(&config)?;
    let mut base = json!({"username": "Brigantine"});
    // Discord fetches the picture itself, so it needs a public address.
    if public_url.starts_with("https://") {
        base["avatar_url"] = json!(format!("{}/icon.png", public_url.trim_end_matches('/')));
    }
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(first) = rx.recv().await {
            tokio::time::sleep(GATHER).await;
            let mut batch = vec![first];
            while let Ok(n) = rx.try_recv() {
                batch.push(n);
            }
            for (content, users) in messages(&batch, &config.players) {
                let mut body = base.clone();
                body["content"] = json!(content);
                body["allowed_mentions"] = json!({"parse": [], "users": users});
                if let Err(e) = post(&config.webhook, &body).await {
                    log::warn!("Discord: {e}");
                }
            }
        }
    });
    Ok(Notices(Some(tx)))
}

fn check(config: &DiscordConfig) -> Result<(), String> {
    let hosts = ["https://discord.com/api/", "https://ptb.discord.com/api/", "https://canary.discord.com/api/", "https://discordapp.com/api/"];
    // A stand-in on this machine is for testing.
    let local = config.webhook.starts_with("http://127.0.0.1:");
    if !local && !hosts.iter().any(|h| config.webhook.starts_with(h)) {
        return Err("the Discord webhook must look like https://discord.com/api/webhooks/…".into());
    }
    for (slot, id) in &config.players {
        if !(id.len() >= 15 && id.bytes().all(|b| b.is_ascii_digit())) {
            return Err(format!("the Discord user ID for {slot} must be the long number from Copy User ID, not a username"));
        }
    }
    Ok(())
}

/// Text from the game, with nothing Discord would format or link.
fn plain(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_control() {
            continue;
        }
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The posts for a batch: text, and the ids each may tag.
fn messages(batch: &[Notice], players: &HashMap<String, String>) -> Vec<(String, Vec<String>)> {
    let id = |name: &str| players.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, id)| id.clone());
    // One line per player for checks, however many pickups it was.
    let mut merged: Vec<Notice> = Vec::new();
    for n in batch {
        if let Notice::Logic { name, new } = n
            && let Some(Notice::Logic { new: sum, .. }) =
                merged.iter_mut().find(|m| matches!(m, Notice::Logic { name: other, .. } if other == name))
        {
            *sum += new;
            continue;
        }
        merged.push(n.clone());
    }
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for n in merged {
        let (name, line) = match &n {
            Notice::Logic { name, new } => {
                (Some(name), format!("**{}** has **{new} new {}** in logic!", plain(name), if *new == 1 { "check" } else { "checks" }))
            }
            Notice::Goal { name, game } => (Some(name), format!("🏆 **{}** reached their goal in {}!", plain(name), plain(game))),
            Notice::Finished => (None, "🎉 Everyone has reached their goal!".to_owned()),
        };
        let user = name.and_then(|n| id(n));
        let line = match &user {
            Some(id) => format!("<@{id}> {line}"),
            None => line,
        };
        match out.last_mut() {
            Some((text, users)) if text.chars().count() + line.chars().count() < MAX_LEN => {
                text.push('\n');
                text.push_str(&line);
                users.extend(user.filter(|u| !users.contains(u)));
            }
            _ => out.push((line, user.into_iter().collect())),
        }
    }
    out
}

enum Sent {
    Ok,
    /// Try again after this long.
    Later(Duration, String),
    Refused(String),
}

/// Errors never name the webhook's address, which is a secret.
async fn post(webhook: &str, body: &Value) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..ATTEMPTS {
        let (url, text) = (webhook.to_owned(), body.to_string());
        let sent = tokio::task::spawn_blocking(move || send(&url, &text)).await.map_err(|_| "the post failed")?;
        match sent {
            Sent::Ok => return Ok(()),
            Sent::Refused(e) => return Err(e),
            Sent::Later(wait, e) => {
                last = e;
                if attempt + 1 < ATTEMPTS {
                    tokio::time::sleep(wait.max(Duration::from_secs(1 << attempt))).await;
                }
            }
        }
    }
    Err(format!("gave up on a post: {last}"))
}

fn send(url: &str, body: &str) -> Sent {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(concat!("BrigantineRelay/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut resp = match agent.post(url).header("Content-Type", "application/json").send(body) {
        Ok(r) => r,
        Err(_) => return Sent::Later(Duration::ZERO, "could not reach Discord".into()),
    };
    let status = resp.status().as_u16();
    match status {
        200..=299 => Sent::Ok,
        429 => {
            let wait = resp.body_mut().read_json::<Value>().ok().and_then(|v| v["retry_after"].as_f64()).unwrap_or(5.0);
            Sent::Later(Duration::from_secs_f64(wait.clamp(0.5, 600.0)), "Discord is limiting posts".into())
        }
        500..=599 => Sent::Later(Duration::ZERO, format!("Discord answered with status {status}")),
        401 | 403 | 404 => Sent::Refused("the webhook does not exist any more; make a new one and put it in the config".into()),
        _ => Sent::Refused(format!("Discord refused a post (status {status})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logic(name: &str, new: usize) -> Notice {
        Notice::Logic { name: name.into(), new }
    }

    #[test]
    fn tags_only_linked_players_and_merges_pickups() {
        let players = HashMap::from([("Mal".to_owned(), "123456789012345678".to_owned())]);
        let got = messages(
            &[logic("mal", 2), logic("Dave", 1), logic("mal", 3), Notice::Goal { name: "mal".into(), game: "Hades".into() }, Notice::Finished],
            &players,
        );
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].0,
            "<@123456789012345678> **mal** has **5 new checks** in logic!\n**Dave** has **1 new check** in logic!\n\
             <@123456789012345678> 🏆 **mal** reached their goal in Hades!\n🎉 Everyone has reached their goal!"
        );
        assert_eq!(got[0].1, ["123456789012345678"]);
    }

    #[test]
    fn names_cannot_tag_or_format() {
        let (text, users) = messages(&[logic("@everyone <@1> **x**\n[a](b)", 1)], &HashMap::new()).remove(0);
        assert!(text.starts_with(r"**\@everyone \<\@1\> \*\*x\*\*\[a\]\(b\)** has"), "{text}");
        assert!(users.is_empty());
    }

    #[test]
    fn long_batches_split() {
        let batch: Vec<_> = (0..100).map(|i| logic(&format!("Player number {i}"), 1)).collect();
        let got = messages(&batch, &HashMap::new());
        assert!(got.len() > 1 && got.iter().all(|(t, _)| t.chars().count() <= 2000));
        assert_eq!(got.iter().map(|(t, _)| t.lines().count()).sum::<usize>(), 100);
    }

    #[test]
    fn checks_the_settings() {
        let c = |webhook: &str, id: &str| check(&DiscordConfig { webhook: webhook.into(), players: HashMap::from([("Mal".into(), id.into())]) });
        assert!(c("https://discord.com/api/webhooks/1/x", "123456789012345678").is_ok());
        assert!(c("https://example.com/api/webhooks/1/x", "123456789012345678").is_err());
        assert!(c("https://discord.com/api/webhooks/1/x", "mal#1234").is_err());
    }
}
