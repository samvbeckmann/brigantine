//! Posts to a Discord channel through a webhook.
//!
//! Notices a couple of seconds apart share one message, which keeps within
//! Discord's limits. A post can only tag the people it means to: names come
//! from the game, so they are escaped and `allowed_mentions` lists the ids.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use crate::settings::Live;
use crate::store::{Found, Store};

const GATHER: Duration = Duration::from_secs(2);
/// Discord allows 2000 characters.
const MAX_LEN: usize = 1900;
const ATTEMPTS: u32 = 5;
/// Items named per player; a release can send dozens.
const MAX_ITEMS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// New checks in logic, and the items that opened them.
    Logic { name: String, new: usize, found: Vec<Found> },
    /// Everything their goal needs is in logic, and the items that did it.
    Go { name: String, found: Vec<Found> },
    Goal { name: String, game: String },
    /// Everyone has reached their goal.
    Finished,
}

/// Where notices go; nowhere while no webhook is set.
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

/// What every post has: the name and picture.
fn base(public_url: &str) -> Value {
    let mut base = json!({"username": "Brigantine"});
    // Discord fetches the picture itself, so it needs a public address.
    if public_url.starts_with("https://") {
        // It also keeps pictures by address, so a new picture needs a new one.
        let version = &format!("{:x}", Sha256::digest(crate::api::ICON))[..8];
        base["avatar_url"] = json!(format!("{}/icon.png?v={version}", public_url.trim_end_matches('/')));
    }
    base
}

pub fn start(live: Live, store: Store, public_url: &str) -> Notices {
    let base = base(public_url);
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(first) = rx.recv().await {
            tokio::time::sleep(GATHER).await;
            let mut batch = vec![first];
            while let Ok(n) = rx.try_recv() {
                batch.push(n);
            }
            let now = live.get();
            let Some(webhook) = now.webhook.clone() else { continue };
            batch.retain(|n| if matches!(n, Notice::Logic { .. } | Notice::Go { .. }) { now.post_logic } else { now.post_goals });
            // Only this room's slots: the settings remember older rooms' too.
            let slots = store.active_room().and_then(|r| r.map_or(Ok(Vec::new()), |r| store.stats(r.id))).unwrap_or_default();
            let tagged = slots
                .into_iter()
                .filter_map(|p| {
                    let link = now.link(&p.name).filter(|l| l.tag)?;
                    Some((p.name, link.user_id.clone()))
                })
                .collect();
            for (content, users) in messages(&batch, &tagged) {
                let mut body = base.clone();
                body["content"] = json!(content);
                body["allowed_mentions"] = json!({"parse": [], "users": users});
                if let Err(e) = post(&webhook, &body).await {
                    log::warn!("Discord: {e}");
                }
            }
        }
    });
    Notices(Some(tx))
}

/// Posts one line to see that a webhook works.
pub async fn test(webhook: &str, public_url: &str) -> Result<(), String> {
    let mut body = base(public_url);
    body["content"] = json!("Test: the Brigantine relay can post here.");
    body["allowed_mentions"] = json!({"parse": []});
    post(webhook, &body).await
}

pub fn check_webhook(webhook: &str) -> Result<(), String> {
    let hosts = ["https://discord.com/api/", "https://ptb.discord.com/api/", "https://canary.discord.com/api/", "https://discordapp.com/api/"];
    // A stand-in on this machine is for testing.
    let local = webhook.starts_with("http://127.0.0.1:");
    if !local && !hosts.iter().any(|h| webhook.starts_with(h)) {
        return Err("the Discord webhook must look like https://discord.com/api/webhooks/…".into());
    }
    Ok(())
}

pub fn check_user_id(id: &str) -> Result<(), String> {
    if (15..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(());
    }
    Err("a Discord user ID is the long number from Copy User ID, not a username".into())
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

/// Who found what: "**Mal** found their **Hook** and **Bow**. They found their **Key**."
fn finds(found: &[Found]) -> String {
    // By finder, in order, with repeats counted.
    let mut by: Vec<(&Found, Vec<(&str, usize)>)> = Vec::new();
    let mut named = 0;
    let mut more = 0;
    for f in found {
        let group = by.iter().position(|(g, _)| (g.own, &g.by) == (f.own, &f.by));
        if let Some((_, n)) = group.and_then(|g| by[g].1.iter_mut().find(|(item, _)| *item == f.item)) {
            *n += 1;
            continue;
        }
        if named == MAX_ITEMS {
            more += 1;
            continue;
        }
        named += 1;
        match group {
            Some(g) => by[g].1.push((&f.item, 1)),
            None => by.push((f, vec![(&f.item, 1)])),
        }
    }
    let mut out = String::new();
    for (f, items) in by {
        let items: Vec<String> =
            items.iter().map(|(item, n)| if *n > 1 { format!("**{}** ×{n}", plain(item)) } else { format!("**{}**", plain(item)) }).collect();
        let items = match items.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => items.concat(),
        };
        out += &match &f.by {
            _ if f.own => format!(" They found their {items}."),
            Some(by) => format!(" **{}** found their {items}.", plain(by)),
            None => format!(" The server sent their {items}."),
        };
    }
    if more > 0 {
        out += &format!(" And {more} more.");
    }
    out
}

/// The posts for a batch: text, and the ids each may tag. `players` are the
/// room's slots whose player is tagged.
fn messages(batch: &[Notice], players: &HashMap<String, String>) -> Vec<(String, Vec<String>)> {
    let id = |name: &str| players.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, id)| id.clone());
    // One line per player for checks, however many pickups it was.
    let mut merged: Vec<Notice> = Vec::new();
    for n in batch {
        if let Notice::Logic { name, new, found } = n
            && let Some(Notice::Logic { new: sum, found: all, .. }) =
                merged.iter_mut().find(|m| matches!(m, Notice::Logic { name: other, .. } if other == name))
        {
            *sum += new;
            all.extend(found.iter().cloned());
            continue;
        }
        merged.push(n.clone());
    }
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for n in merged {
        let user = match &n {
            Notice::Logic { name, .. } | Notice::Go { name, .. } | Notice::Goal { name, .. } => id(name),
            Notice::Finished => None,
        };
        // The tag says who, unless they play several slots.
        let who = |name: &str| match &user {
            Some(id) if players.values().filter(|u| *u == id).count() == 1 => format!("<@{id}>"),
            Some(id) => format!("<@{id}> (**{}**)", plain(name)),
            None => format!("**{}**", plain(name)),
        };
        let line = match &n {
            Notice::Logic { name, new, found } => {
                format!("{} has **{new} new {}** in logic!{}", who(name), if *new == 1 { "check" } else { "checks" }, finds(found))
            }
            Notice::Go { name, found } => format!("🏁 {} is in **go mode**!{}", who(name), finds(found)),
            Notice::Goal { name, game } => format!("🏆 {} reached their goal in {}!", who(name), plain(game)),
            Notice::Finished => "🎉 Everyone has reached their goal!".to_owned(),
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
        401 | 403 | 404 => Sent::Refused("the webhook does not exist any more; make a new one".into()),
        _ => Sent::Refused(format!("Discord refused a post (status {status})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_who_is_in_go_mode() {
        let (text, _) = messages(&[logic("Mal", 2), Notice::Go { name: "Mal".into(), found: Vec::new() }], &HashMap::new()).remove(0);
        assert_eq!(text, "**Mal** has **2 new checks** in logic!\n🏁 **Mal** is in **go mode**!");
    }

    fn logic(name: &str, new: usize) -> Notice {
        Notice::Logic { name: name.into(), new, found: Vec::new() }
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
            "<@123456789012345678> has **5 new checks** in logic!\n**Dave** has **1 new check** in logic!\n\
             🏆 <@123456789012345678> reached their goal in Hades!\n🎉 Everyone has reached their goal!"
        );
        assert_eq!(got[0].1, ["123456789012345678"]);
    }

    #[test]
    fn says_what_was_found_and_by_whom() {
        let f = |item: &str, by: Option<&str>| Found { item: item.into(), by: by.map(Into::into), own: by == Some("Mal"), progression: true };
        let found = vec![f("Hook", Some("Dave")), f("Key", Some("Mal")), f("Bow", Some("Dave")), f("Hook", Some("Dave")), f("Map", None)];
        // Two slots of the same person are told apart by name.
        let players = HashMap::from([("Mal".to_owned(), "1".to_owned()), ("Alt".to_owned(), "1".to_owned())]);
        let (text, _) = messages(&[Notice::Logic { name: "Mal".into(), new: 2, found }], &players).remove(0);
        assert_eq!(text, "<@1> (**Mal**) has **2 new checks** in logic! **Dave** found their **Hook** ×2 and **Bow**. They found their **Key**. The server sent their **Map**.");
        let many: Vec<_> = (0..40).map(|i| f(&format!("Item {i}"), Some("Dave"))).collect();
        assert!(finds(&many).ends_with("and **Item 4**. And 35 more."), "{}", finds(&many));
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
        assert!(check_webhook("https://discord.com/api/webhooks/1/x").is_ok());
        assert!(check_webhook("https://example.com/api/webhooks/1/x").is_err());
        assert!(check_user_id("123456789012345678").is_ok());
        assert!(check_user_id("mal#1234").is_err());
    }
}
