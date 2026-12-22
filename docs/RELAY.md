# Brigantine Relay: Design

**Status:** design agreed in outline, steps 1 to 5 of the build order are built, except running the logic on Linux.

**Scope:** one room at a time. The relay follows one active room. Finished rooms stay readable as history until they're deleted.

The Brigantine Relay is an always-on service. It:

- stays connected to a multiworld room
- records what happens there, with times
- works out logic for every slot
- serves that history and those stats to anyone in the room running Brigantine
- posts to Discord

It replaces the "N new checks in logic" announcements the app makes today. It also fills the gaps the app can't, because the app only sees what happens while it's open.

## Goals

1. **Complete, timed history.** Every check, item, deathlink and feed message, timed, for every player, including while nobody has Brigantine open.
2. **Stats.** Checks over time for each player (the graph), deathlinks sent by each player, checks per hour, time since last check, in-logic counts for everyone, and goal times.
3. **Logic for everyone.** In-logic counts and "new checks in logic" for every slot whose apworld the relay has, not only the slots someone has open in Brigantine.
4. **Discord.** A post when a player gets new checks in logic, and when a player reaches their goal.
5. **Brigantine integration.** When you connect to a room the relay tracks, Brigantine:
   - fills the feed with the backlog
   - shows the graph and the deathlink counts
   - shows everyone's in-logic counts
   - leaves the announcements to the relay

**Not goals:**

- Replacing or forking the Archipelago server. The relay is an ordinary client.
- Hosting games.
- Following several rooms at once. Switching rooms archives the current one.
- Being a public service for other groups. One admin: you.

## What it reuses

Most of the hard parts already exist in this repo.

| Need | Existing code | Change |
| --- | --- | --- |
| Archipelago protocol, connect, reconnect | `crates/brigantine-ap` (`connection.rs`, `protocol.rs`) | none |
| Deduplicated feed from several slot connections | `brigantine-ap/src/session.rs` (`Session`, `LogEntry`) | none |
| Per-slot logic input (items, missing, slot data, hints) | `Session::ut_input` → `UtInput` | none |
| Running Universal Tracker | `bridge/brigantine_bridge` (Python) + `crates/brigantine-ut` (driver) | done: the driver is its own crate, with a `Host` trait and Windows, Linux and source-checkout launchers |
| "New checks in logic" rule | `src/lib/ut/store.svelte.ts` `announce()` | port to Rust in the relay |
| Data package cache | `brigantine-ap/src/datapackage.rs` | none |

**Language: Rust**, as a new binary crate `crates/brigantine-relay` in the workspace. It shares `brigantine-ap` and the extracted Universal Tracker driver with the app, so both apply the protocol and the logic rules the same way.

## Architecture

```
            archipelago.gg room (or any AP server)
                 ▲   one tracker connection per slot
                 │
┌────────────────┴──────────────────────────────────────┐
│ brigantine-relay  (one process, one active room)       │
│                                                        │
│  RoomWorker for the active room                        │
│   ├─ Session (brigantine-ap): feed, items, checks      │
│   ├─ Recorder → SQLite events                          │
│   ├─ Logic → one bridge process (Python + UT)          │
│   │     └─ announce(): new checks in logic             │
│   └─ Notifier → Discord webhook (and optional AP chat) │
│                                                        │
│  HTTP API (axum): history, stats, live WebSocket       │
└────────────────┬──────────────────────────────────────┘
                 │ HTTPS (Caddy): brigantine.gmscreen.org
                 ▼
        Brigantine apps (each player)      Discord channel
```

### Connections to the room

- **Full tracker logins.** The relay logs in to every slot in the room as a tracker. These are full logins: tags `Tracker` and `BrigantineRelay`, all items, slot data. That's what Brigantine's own slot connections do today, and it's what Universal Tracker needs: each slot's received items, missing locations and slot data. The lighter observer logins in `observe.rs` don't carry items or slot data, so they aren't enough.
- **Deathlinks.** Every connection carries the `DeathLink` tag, so one dropped login doesn't lose deaths. `Session` reports each death once, as it does in the app.
- **Room-wide messages.** Every connection receives them, and `Session` already deduplicates them.
- **Password.** Archipelago has one password for the whole room, not one per slot. It goes in the room's config.
- **No player account needed.** Archipelago logins are by slot name, so the relay logs in to each slot directly, the way a tracker app would. It never checks locations or sends anything to the game, and needs no one's game running. It only needs the slot names, and the room's password if there is one. On archipelago.gg the names come from the room page; elsewhere you give one slot name and it learns the rest from that first login.
- **Why every slot, not one.** A single login would get the room-wide feed and deathlinks. But the server only tells a login about its own slot's checks and received items, and those are what the per-player stats, check times and logic need.
- **Login announcements.** The server announces each tracker login in chat. The relay keeps its connections open and backs off on reconnect, so this happens once per slot, not repeatedly.

### Finding and keeping the room (archipelago.gg)

- **Setting the room.** The room is set by its URL, `https://archipelago.gg/room/<id>`. The relay looks up the room's current port from archipelago.gg's room status API and connects to `archipelago.gg:<port>`.
- **Room shutdowns.** archipelago.gg stops a room two hours after its last check, and a woken room can come back on a different port. When the relay loses its last connection it looks the room up again every few seconds, slowing to once a minute.
- **Sleeping rooms.** Looking a room up doesn't wake it; only opening the room's page does. The relay never opens the page. Nobody is playing while a room sleeps, so it checks once a minute and reconnects after a player wakes it.
- **Trackers don't keep a room awake.** Only new checks count as activity, so the relay doesn't hold idle rooms open.
- **Wrong room.** Hosts reuse ports. The relay compares the seed before logging in, so it never joins someone else's room on an old port.
- **Gaps.** While disconnected, the relay records a gap event. Graphs then show the unknown stretch honestly instead of a false flat line.
- **Self-hosted servers** are added as plain `host:port`.

The room behavior comes from reading Archipelago's published source: `/api/room_status/<id>` gives `last_port`, `last_activity`, `timeout` and `players`. Still to confirm with a real room on archipelago.gg, which may run a different version: following it through a shutdown and back.

### Recording

All data lives in one SQLite file (via `rusqlite`) on the server's disk.

- `rooms`: id, server or room URL, seed, room password, Discord webhook, hash of the read token, created and finished times. At most one room is active; the rest are archived.
- `slots`: room, team, slot number, name, game, total locations.
- `discord_links`: slot name → Discord user ID, label, and whether to tag. Kept across rooms.
- `events`, append-only: `id` (the cursor clients page by), room, time, kind, team, slot, and JSON data. The kinds:
  - `check`: a slot's newly checked locations. These come from the slot's own connection, so every check has a time. Checks made while the relay was away are marked `late`: only the time it learned of them is known. Items and goals are marked the same way.
  - `item`: an item a slot received, with sender, location and flags.
  - `deathlink`: who died and the cause, from the death notice's source and cause.
  - `message`: a feed line, as the parts `Session` already produces.
  - `logic`: a slot's in-logic, sequence-break and out-of-logic counts after each logic update.
  - `announce`: "N new checks in logic", tied to the pickup that caused it.
  - `goal`: a player reached their goal.
  - `hint`, `join`, `part`: for now these are recorded only as `message` lines.
  - `gap`: start and end of a relay outage.

Stats are derived from events, either in queries or in a small in-memory summary of the active room that's rebuilt at startup. Nothing derived is stored, so new stats can be computed back over archived rooms.

### Logic and announcements

- **One bridge.** The active room gets one bridge process: Python, Archipelago, Universal Tracker, and the `brigantine_bridge` apworld. Universal Tracker builds from one `Players` folder, which holds the room's YAMLs. Switching rooms restarts the bridge with the new room's folder.
- **Which slots.**
  - Slots whose game has its apworld installed on the relay get logic.
  - Games that can't rebuild from slot data also need the player's YAML.
  - Slots the relay can't do logic for are marked so in stats, with no logic counts.
- **When the announcement fires.** The rule is the app's rule, ported:
  - When an update follows items a slot received, compare the checks fully in logic with the previous update. If there are new ones, record an `announce` event and notify.
  - Connect, reconnect, YAML changes and bridge restarts only reset what the relay has seen.
  - Players who have reached their goal are left out.
- **If the bridge fails,** it's started again after 1, 5, then every 30 minutes. Until then the apps' logic counts.
- **The bridge installs itself.** At startup the relay puts its own version of the bridge apworld in the Archipelago install when it's missing or outdated.
- **Where it posts.**
  - **Discord**, through the webhook in the relay's settings. The message looks like "**Mal** has **17 new checks** in logic!". It can link to the game and room.
  - **Archipelago chat**, optional and off by default. The relay is logged in to every slot, so it can post as the slot itself, as the app does now.

### Logic from the apps (for small machines)

A relay without Universal Tracker can still announce. Each Brigantine app already works out logic for its own slots. When attached to a relay, the app sends its in-logic counts and its "new checks in logic" results to the relay instead of announcing them itself. The relay records them and posts them to Discord.

- **Covers:** only slots someone has open in Brigantine, and only while it's open. The relay's history, graph and deathlink counts are complete either way.
- **Which applies:** one source per slot. If the relay can do a slot's logic, it uses its own results; otherwise it accepts the app's.
- **Duplicates:** if two players have the same slot open, the relay posts each pickup once. The slot's item count tells pickups apart.
- **How it's sent:** over the live WebSocket the app already has open, as `{team, slot, in_logic, breaks, out, goal, new, items}`. `new` is 0 unless a pickup just added checks.

### Discord

- **The first version uses a webhook, not a bot.** It needs no bot account, no permissions setup and no gateway connection. You paste the channel's webhook URL into the relay's settings. It carries over when you switch rooms, and a room can override it.
- **What it posts:** new checks in logic, players reaching their goal, and the whole room finishing. Deathlinks are recorded for stats but never posted.
- **Posts as Brigantine.** Each post sets the webhook's `username` to "Brigantine" and `avatar_url` to the app icon, served by the relay itself at `https://brigantine.gmscreen.org/icon.png`. The webhook's own name and picture in Discord don't matter.
- **Tagging players.**
  - Each slot can be linked to a Discord user in the admin UI. Posts about that slot then tag them: "<@id> **Mal** has **17 new checks** in logic!".
  - Webhooks can only tag by numeric user ID, not by username. To get an ID, turn on Developer Mode in Discord's settings, then right-click the person and choose Copy User ID.
  - Each slot also has a "tag" switch, for players who want to be named but not pinged.
  - Links are remembered by slot name, so a new room with the same slot names fills them in automatically.
  - Every post sets Discord's `allowed_mentions` to only the users it means to tag. Slot names, item names and other text from the game are escaped, so a slot named `@everyone` can't ping the whole server.
- **Rate limits:** Discord limits webhooks to roughly 30 posts a minute. Posts within a couple of seconds of each other are batched into one message.
- **Later:** a real bot only if you want commands, such as `/stats` or `/graph` in Discord.

### HTTP API

All routes are under `/v1`, over HTTPS only.

| Route | Auth | Purpose |
| --- | --- | --- |
| `GET /rooms/{room}` | room token | Summary: players, check counts, in-logic counts, deathlinks per player, goals, relay status |
| `GET /rooms/{room}/events?since={id}&kinds=…&limit=…` | room token | Event history, paged by cursor |
| `GET /rooms/{room}/live` | room token | WebSocket: the backlog, then live events. The first message carries the token and what to send (`kinds`, and either `since` or `tail`, how many earlier feed lines; the other kinds come whole), so the token never appears in an address |
| `POST /rooms` | admin | Set a new active room: URL or address, password. Archives the current one |
| `PATCH /rooms/{room}` / `DELETE` | admin | Change, pause or delete a room |
| `PUT /rooms/{room}/yamls/{file}` | admin | Upload a YAML for logic |
| `GET /rooms/{room}/logic/{slot}` | room token | A slot's full logic results: checks in logic, sequence breaks and out of logic |
| `GET /rooms/{room}/logic/{slot}/explain/{location}` | room token | Why a check isn't in logic |
| `GET /health` | none | For monitoring |

- **Room tokens.** Each room has a random read token. Only its hash is stored. You share one link per room, `https://brigantine.gmscreen.org/r/{room}#{token}`, which players paste into Brigantine. A new room gets a new link, so players of one room can't read another. Making a new link for a room ends the old one, including sockets already open on it.
- **Admin password.** Management routes need the admin password, set in the relay's environment. The admin UI is the main way to use them; a CLI can come later.

## Changes in the Brigantine app

1. **Options ▸ Relay.** *Built.* Paste a room link, stored per seed. A room can have one relay.
2. **Matching the room.** *Built.* When a connected room's seed matches the relay room, the app opens the live WebSocket.
3. **Feed backlog.** *Built.*
   - Earlier messages fill the Full Feed and your personal feeds, with real times.
   - Lines from before you connected are dimmed, above a "You connected" divider. Each new day gets a heading.
   - Lines the app also received itself are shown once.
4. **Tracker panel.** *Built.*
   - In-logic count for every player.
   - Deathlinks sent, per player.
   - Time since each player's last check.
5. **Graph panel.** *Built.*
   - Checks over time, a line per player, as a percent of their game or a count.
   - Each player has a color of their own. The Tracker's progress colors would give players at a similar percent the same line.
   - Deathlinks as skulls on the line of the player who sent them. Gaps shaded.
6. **Your own slots only.** *Built.* If the relay can't be reached, the app goes back to its own tracker logins until it can. With a relay attached, the app connects only the slots you add, as it does now, and stops its background tracker logins to everyone else's slots. Everyone's progress, check times, deathlinks and in-logic counts come from the relay instead. That also means fewer join messages in the room's chat.
7. **Logic without a local install.** *Not built yet;* so far the relay sends only counts. The relay serves each slot's full logic results: the lists of checks in logic, sequence breaks and out of logic. A player without Archipelago and Universal Tracker installed then gets a working In Logic panel and map colors from the relay. Players with a local install keep using it, since it updates instantly. "Why isn't this in logic?" explanations can also be asked of the relay.
8. **Announcements.** *Built.* While a relay is attached, the app's own announcements turn off and the relay's `announce` events show in the feed instead, so nothing posts twice. Without a relay, the app behaves as it does today.

## Admin UI

The relay serves a small web admin at `/admin`. It's built with Svelte, the same `theme.css` and the same components as the app, so it looks like Brigantine. You sign in with the admin password, which is set in the relay's environment. Sessions are kept in a cookie.

Being a web page, it works from any browser, including a phone. Whoever hosts the relay doesn't need Brigantine installed.

**Home: the active room.** The admin opens on it:
- name, seed and connection state: connected, reconnecting, sleeping, or failed, with the reason
- how many slots are logged in, and the last event time
- the sections below

**New room:**
1. Paste an archipelago.gg room URL or a `host:port`.
2. The relay looks the room up and connects once to read the slot list.
3. Enter the room's password, if it has one.
4. Confirm. The current room is archived and the relay switches over.

**Archived rooms:** a list with dates and final stats, each with its share link and a Delete button.

**Active room sections:**
- **Slots:** a table with each slot's name, game and login state. Each row has a Discord user field, which takes a user ID and shows a label you choose, such as their name, plus a Tag switch. Its logic state is one of: ready; needs YAML, with an upload button; no apworld for this game; or failed, with the error. It also shows check counts and the last check.
- **Discord:** the webhook URL, a Send test message button, and which events to post: new checks in logic, goals.
- **Announcements:** whether to also post in the game's chat.
- **Sharing:** the room link for players, with Copy and Regenerate (regenerating cuts off the old link).
- **Actions:** Pause, Reconnect now, Restart logic, Archive (stop following it), and Delete, which asks for confirmation and says the history goes with it.
- **Activity:** the last few hundred events and relay log lines, to see what it's doing.

**Apworlds:**
- a list of installed apworlds and their versions
- upload or remove an apworld, which restarts the bridge
- the Archipelago and Universal Tracker versions in use

**Settings:**
- the admin password
- the default Discord webhook
- how many days to keep archived rooms
- a link to the relay's health and version

The same API routes back the admin UI and the admin CLI, so neither can do something the other can't.

## Hosting

The relay holds long-lived connections and Python processes, so it needs an always-on machine. Serverless options like Lambda, or free tiers that sleep when idle like Render, don't fit.

**Memory sets the floor.**
- The relay itself is tiny: a Rust binary and a SQLite file, well under 100 MB.
- Universal Tracker is the heavy part: Python plus every apworld. Measured on Windows with a full Archipelago install: 127 MB at startup, 216 MB (also the peak) while tracking three slots of 1117, 749 and 408 locations. That's roughly 30 MB per slot on top of the startup cost. It varies by game, so check again with bigger rooms.
- To fit small machines, logic can be turned off. Without logic on the relay, it still records everything: history, the graph and deathlinks. It can still announce for slots someone has open in Brigantine, using logic from the apps.

### Free options

| Option | Machine | Good for | Catches |
| --- | --- | --- | --- |
| **Oracle Cloud Always Free** | ARM VM, 2 OCPUs and 12 GB of memory in total, free with no time limit | Everything, with lots of room | A credit card is needed to sign up. Free capacity in popular regions can be hard to get. Oracle may reclaim Always Free VMs that look idle for 7 days (CPU, network and memory all under 20%), and a quiet relay could look idle. Upgrading the account to Pay As You Go reportedly avoids this while the usage stays within the free allowance. Add a budget alert. |
| **Google Cloud e2-micro** (chosen) | 2 shared vCPUs (a quarter of a CPU sustained), 1 GB memory, 30 GB standard disk, free with no time limit in us-west1, us-central1 or us-east1 | Everything, for a typical room | By the measurements above, a room of around ten slots should fit in 1 GB; add swap as a safety margin and install only the room's games. Logic updates will be slower on a quarter of a CPU, and logic from the apps remains the fallback. Pick a *standard* disk: the console's default disk type is billed. Only 1 GB a month of outgoing traffic is free; the relay's events are small, but a Cloudflare Tunnel counts against it too. |
| **Your own PC** | Whatever you have | Everything, at no cost | Only up while the PC is on. Brigantine could run the relay itself in the background. |

- **Not free:** AWS no longer has a long-term free tier for new accounts. Since July 2025, new accounts get up to $200 in credits on a 6-month free plan. After that, a small instance is roughly $10–15 a month.
- **HTTPS: `brigantine.gmscreen.org`.**
  - Reserve a static external IP for the VM. The free tier doesn't charge for the IP while the free VM uses it.
  - Add an `A` record for `brigantine` pointing to that IP, wherever `gmscreen.org`'s DNS is managed.
  - Open ports 80 and 443 in the VM's firewall.
  - Caddy then gets and renews the certificate on its own.
  - Cloudflare Tunnel isn't needed. It would only matter for running the relay on a home PC.

### Setup on a VM

- **Containers:** Docker Compose with two containers:
  - **`relay`:** the Rust binary, the admin UI, Python, an Archipelago source checkout, Universal Tracker and the bridge. The bridge runs as a child process. A version file pins the Archipelago and Universal Tracker versions.
  - **`caddy`:** HTTPS for `brigantine.gmscreen.org`, with automatic certificates.
- **Storage, on a mounted volume:**
  - the SQLite file
  - `custom_worlds/`, for apworlds
  - `rooms/{room}/Players/`, for each room's YAMLs
- **Backups:** a nightly copy of the SQLite file to Google Cloud Storage. Its free tier includes 5 GB in the same US regions.
- **Updates:** pull and restart the container. The relay reconnects and records the restart as a gap.
- **Builds:** an x86 image for Google. ARM can be added if you ever move to Oracle.
- **Swap:** a 1–2 GB swap file on the VM, as a safety margin for Universal Tracker.

**Apworld versions must match the seed.** The apworlds on the relay must be the versions the seed was generated with. The simplest setup copies the generating machine's apworlds and YAMLs to the relay when adding a room, using the admin UI's uploads.

## Security and privacy

- **Stored secrets.** The relay stores chat, the room password and the Discord webhook URLs.
  - Room tokens are hashed.
  - The database is readable only by the relay's container user.
  - The room password is kept in plain text, because the relay needs it to log in. If that matters, encrypt it with a key from the environment.
- **Retention.** An archived room is deleted a set number of days after it's archived, 30 by default.
- **Isolation.** Each room's data is only served to holders of that room's token.
- **Etiquette.** The relay appears as tracker logins for every slot, so tell the group before adding their room.

## Build order

1. **Extract the Universal Tracker driver.** *Done.* Move the bridge driver out of `src-tauri/src/ut.rs` into a new crate, `crates/brigantine-ut`, with no Tauri dependency. Make the launch command configurable, `ArchipelagoLauncher.exe` on Windows or `python Launcher.py` on Linux. The app keeps working unchanged.
2. **Relay core, run locally.** *Built, in `crates/brigantine-relay`; tested against a local server.* Copy `relay.example.toml` to `relay.toml`, then `cargo run -p brigantine-relay -- relay.toml`. Add `stats` to print what's recorded.
   - The room from a config file, full tracker logins and reconnects.
   - SQLite recording of checks, items, deathlinks, feed lines and gaps.
   - Still to do: try it on a real archipelago.gg room.
3. **API and app integration.** *Built.* `brigantine-relay relay.toml link` makes the room's link.
   - Room tokens, events, summary and live WebSocket.
   - In Brigantine: the Relay option, feed backlog, and deathlink counts in the Tracker panel.
4. **Graph panel** in Brigantine. *Built.*
5. **Logic and Discord.** *Built, in `src/logic.rs` and `src/discord.rs`; tested against a local room and a stand-in for Discord.* Until the admin UI, the webhook and tags are set in `[discord]` in the config; leave a slot out to name its player without a tag.
   - The bridge on the relay and in-logic counts for everyone.
   - Still to do: check the logic on Linux, and serve full logic results to apps without Universal Tracker.
   - Logic from the apps, for slots the relay can't do.
   - Announcements to Discord, and the app deferring to the relay.
6. **Admin UI.** The active room, switching rooms, archived rooms, slots, uploads, Discord settings and sharing links.
7. **Deployment.** The Docker image, Compose with Caddy, swap, backups, and a short guide for Google Cloud's free e2-micro at `brigantine.gmscreen.org`.
8. **Later:** the admin CLI, room retention, and an optional Discord bot.

Steps 2–4 deliver the graph and deathlink counts without logic. Step 5 adds the Discord announcements.

## Open questions

- **Discord.** Is a webhook enough to start with, or do you want bot commands soon?
- **Archipelago chat.** Should the relay also announce in the game's chat, or only in Discord? The design defaults to Discord only, with chat as an option.

Neither blocks the build; the defaults above apply until decided.
