# Brigantine Relay: Design

**Status:** design agreed in outline, steps 1 to 7 of the build order are built. To host it, see [HOSTING.md](HOSTING.md).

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
2. **Stats.** Checks done and in logic over time for each player (the graph), deathlinks sent by each player, checks per hour, time since last check, in-logic counts for everyone, and goal times.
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
- **Gaps.** While disconnected, the relay records a gap event. Coming back, it learns every check and goal it missed, but not when they happened. The checks graph shades a gap only if there were any; in a gap without them, its flat line is right. The in-logic graph shades the same gaps. The deaths graph shades every gap, since missed deaths can't be learned later.
- **Self-hosted servers** are added as plain `host:port`.

The room behavior comes from reading Archipelago's published source: `/api/room_status/<id>` gives `last_port`, `last_activity`, `timeout` and `players`. Still to confirm with a real room on archipelago.gg, which may run a different version: following it through a shutdown and back.

### Recording

All data lives in one SQLite file (via `rusqlite`) on the server's disk.

- `rooms`: id, server or room URL, seed, read token and its hash, created and finished times. At most one room is active; the rest are archived. `trimmed` is when an archived room's details were deleted.
- `slots`: room, team, slot number, name, game, total locations.
- `settings`: the room to follow with its password, the Discord webhook, what to announce, and the known Discord people (ID and name), and who plays each slot name (and whether to tag them). Kept across rooms.
- `events`, append-only: `id` (the cursor clients page by), room, time, kind, team, slot, and JSON data. The kinds:
  - `check`: a slot's newly checked locations. These come from the slot's own connection, so every check has a time. Checks made while the relay was away are marked `late`: only the time it learned of them is known. Items and goals are marked the same way.
  - `item`: an item a slot received, with sender, location and flags.
  - `hint`: hints that are new or changed (found, or another status). The latest one for a check is how it stands now.
  - `deathlink`: who died and the cause, from the death notice's source and cause.
  - `message`: a feed line, as the parts `Session` already produces.
  - `logic`: a slot's in-logic, sequence-break and out-of-logic counts after each logic update.
  - `announce`: "N new checks in logic", with the items that opened them and who found each.
  - `go`: a player entered go mode (everything their goal needs is in logic), with the items that did it.
  - `goal`: a player reached their goal.
  - `color`: the color a player picked in their app, as `#rrggbb`. The latest counts. Any app in the room can send one, as `{"color": {"team", "slot", "color"}}` on its live socket.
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
  - Go mode is announced the same way, once per player and room, when the goal comes into logic without sequence breaks. The first result known for a player doesn't count, since it may be old news.
- **If the bridge fails,** it's started again after 1, 5, then every 30 minutes. Until then the apps' logic counts.
- **The bridge installs itself.** At startup the relay puts its own version of the bridge apworld in the Archipelago install when it's missing or outdated.
- **Where it posts.**
  - **Discord**, through the webhook in the relay's settings. The message says who, how many and why: "@Mal has **17 new checks** in logic! **Dave** found their **Grappling Hook**."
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
  - Discord people are saved once in the admin UI, and each slot picks one. Posts about that slot then tag them in place of the slot name, or with it when they play several slots in the room.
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
| `GET /rooms/{room}/live` | room token | WebSocket: the backlog, then live events. The first message carries the token and what to send (`kinds`, and either `since` or `tail`, how many earlier feed lines; the other kinds come whole), so the token never appears in an address. After that the app can send `{"watch": [[team, slot], …]}` for full logic lists, now and on every change, and `{"explain": {id, team, slot, location}}` for why a check isn't in logic. A check's name is sent once per connection, then only its id. It also gets `opens`: per slot, how many checks each hinted progression item would put in logic, sent whole whenever a count changes |
| `/admin/…` | admin session | What the admin page does: `state`, `room`, `rooms`, `players`, `settings`, `logic`, `files`, `activity`. Requests that change something need the header `X-Brigantine: admin`, which other sites can't send |
| `GET /health` | none | For monitoring |

- **Room tokens.** Each room has a random read token. Requests are checked against its hash; the token itself is kept only so the admin page can show the link again. You share one link per room, `https://brigantine.gmscreen.org/r/{room}#{token}`, which players paste into Brigantine or open in a browser (see Players' page). A new room gets a new link, so players of one room can't read another. Making a new link for a room ends the old one, including sockets already open on it.
- **Admin password.** Management routes need a sign-in with the admin password; see Admin UI. A CLI can come later.

## Changes in the Brigantine app

1. **Room menu in the top bar,** with the web tracker address below it. *Built.* Paste a room link, stored per seed. A room can have one relay.
2. **Matching the room.** *Built.* When a connected room's seed matches the relay room, the app opens the live WebSocket.
3. **Feed backlog.** *Built.*
   - Earlier messages fill the Full Feed and your personal feeds, with real times.
   - Lines from before you connected look like the rest. Each new day gets a heading.
   - Lines the app also received itself are shown once.
4. **Tracker panel.** *Built.*
   - In-logic count for every player.
   - Deathlinks sent, per player.
   - Time since each player's last check.
5. **Graph panel.** *Built.*
   - Checks over time, a line per player, as a percent of their game or a count.
   - Each player has a color of their own. The Tracker's progress colors would give players at a similar percent the same line.
   - Deathlinks as skulls on the line of the player who sent them. Gaps shaded where the lines can be wrong.
6. **Your own slots only.** *Built.* If the relay can't be reached, the app goes back to its own tracker logins until it can. With a relay attached, the app connects only the slots you add, as it does now, and stops its background tracker logins to everyone else's slots. Everyone's progress, check times, deathlinks and in-logic counts come from the relay instead. That also means fewer join messages in the room's chat.
7. **Logic without connecting or installing anything.** *Built, but for map colors.* The In Logic panel lists every player the relay follows, not only connected slots, and shows their full lists from the relay, with the reasons why a check is out. A connected slot uses this PC's Universal Tracker, and the relay's lists when there is none. The lists come over the live socket, only for the slots an app shows. Coloring the map from them is not built yet.
8. **Announcements.** *Built.* While a relay is attached, the app's own announcements turn off and the relay's `announce` events show in the feed instead, so nothing posts twice. Without a relay, the app behaves as it does today.

## Players' page

*Built, in `src/room`.* A room link opened in a browser shows the app's own In Logic, Tracker, Received Items, Hints and Full Feed panels, with the graph under the Tracker, for players without Brigantine. It is made for phones: one panel at a time with tabs at the bottom. A larger screen shows In Logic beside one of the others, and a wide one In Logic, the Tracker and one more.

- The player picks who they are once. The browser remembers that, the link and any skipped checks, so `https://brigantine.gmscreen.org` alone works from then on.
- It reads the same live socket as the app, with the same token, and can change nothing in the room.
- Items and hints come from the `item` and `hint` events, so they also show while the room sleeps. Hints start with only the player's own. Where a table would not fit, both are lists.
- Packs (the map and the item grid) are left to the desktop app for now.
- Like the app without a connected slot, it can't ask for hints.

## Admin UI

*Built, in `src/admin` (the page) and `crates/brigantine-relay/src/admin.rs` (its routes).* The relay serves it at `/admin`. It's built with Svelte and the app's own `theme.css` and controls, so it looks like Brigantine. It works from any browser, including a phone.

Build it with `npm run build:admin` before `cargo build -p brigantine-relay`, which embeds it. Without that, the relay still builds and shows a note in its place.

**Signing in.**
- One password. The first start prints a setup link that lets you choose it; `brigantine-relay CONFIG admin` makes a new link, also when the password is forgotten. A link works once, for a day. Only an Argon2 hash is stored.
- Or set `BRIGANTINE_ADMIN_PASSWORD` in the environment, for containers. It then can't be changed on the page.
- Signing in lasts 30 days, in a cookie scripts can't read. Changing the password signs every browser out. Wrong passwords are slowed down.

**Room**
- Connection state: in the room, connecting, reconnecting, asleep, paused, or stopped with the reason, such as a wrong room password. The relay no longer exits on those; it waits for you to fix them.
- Change room: paste a room URL and look it up to see its players, or give a `host:port` and any slot name. Switching archives the current room.
- Reconnect, Pause and Archive.
- The link for players, with Copy and Replace. The token is kept in the database so it can be shown again; links from before the admin page can only be replaced.
- Players: login state, checks, logic state, and for each a dropdown of who plays it on Discord, with a Tag switch. The choice is remembered by slot name, so it carries over to the next room.

**Discord:** the webhook (only its last four characters are ever shown), a test message, which announcements to post, in Discord and in the game's chat, and the people: names with their Discord user IDs, kept between rooms and offered in the players' dropdowns.

**Logic:** the bridge's state and versions, Restart logic, and the install's player YAMLs and apworlds, to upload or remove. Universal Tracker reads every YAML in the one `Players` folder, so it should hold just the active room's.

**History:** archived rooms with their stats, link and Delete; the active room's latest events; and the relay's log.

**Settings:** how many days archived rooms keep all their details (30 by default, 0 for forever) and the admin password.

Everything set here lives in the relay's database. The config file's room, Discord and chat settings only fill it in the first time.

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
| **Google Cloud e2-micro** (chosen) | 2 shared vCPUs (a quarter of a CPU sustained), 1 GB memory, 30 GB standard disk, free apart from its address, with no time limit, in us-west1, us-central1 or us-east1 | Everything, for a typical room | By the measurements above, a room of around ten slots should fit in 1 GB; add swap as a safety margin and install only the room's games. Logic updates will be slower on a quarter of a CPU, and logic from the apps remains the fallback. The machine needs a public IPv4 address, which Google bills at $0.005 an hour, about $3.65 a month. Pick a *standard* disk: the console's default disk type is billed. Only 1 GB a month of outgoing traffic is free; the relay's events are small, but a Cloudflare Tunnel counts against it too. |
| **Your own PC** | Whatever you have | Everything, at no cost | Only up while the PC is on. Brigantine could run the relay itself in the background. |

- **Not free:** AWS no longer has a long-term free tier for new accounts. Since July 2025, new accounts get up to $200 in credits on a 6-month free plan. After that, a small instance is roughly $10–15 a month.
- **HTTPS: `brigantine.gmscreen.org`.**
  - Reserve a static external IP for the VM. Any public IPv4 address costs the same, static or not.
  - Add an `A` record for `brigantine` pointing to that IP, wherever `gmscreen.org`'s DNS is managed.
  - Open ports 80 and 443 in the VM's firewall.
  - Caddy then gets and renews the certificate on its own.
  - A tunnel, such as Cloudflare's, doesn't save the address's cost on Google. It would let players in without one, but archipelago.gg and Discord are IPv4 only, so the relay couldn't reach them. Google's way around that, Cloud NAT, needs a paid address too. On a home PC a tunnel does work.

### Setup on a VM

- **Containers:** Docker Compose with two containers:
  - **`relay`:** the Rust binary, the admin UI, Python, an Archipelago source checkout, Universal Tracker and the bridge. The bridge runs as a child process. `deploy/Dockerfile` pins the Archipelago and Universal Tracker versions.
  - **`caddy`:** HTTPS for `brigantine.gmscreen.org`, with automatic certificates.
- **Storage, on a mounted volume:**
  - the SQLite file
  - `custom_worlds/`, for apworlds
  - `Players/`, for the active room's YAMLs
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
- **Retention.** A set number of days after a room is archived, 30 by default, its details are deleted: chat, items, hints, announcements, the names of checks and the causes of death. What the graph and stats are drawn from stays until the room is deleted by hand: each player's name, game and color, and the times of checks, goals, deathlinks, in-logic counts and gaps. Its link keeps working and opens just the Tracker and graph. Following a trimmed room again records its items and hints anew.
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
5. **Logic and Discord.** *Built, in `src/logic.rs` and `src/discord.rs`; tested against a local room and a stand-in for Discord.*
   - The bridge on the relay and in-logic counts for everyone.
   - On Linux it gives the same counts as on Windows, checked with a three-player room.
   - Still to do: serve full logic results to apps without Universal Tracker.
   - Logic from the apps, for slots the relay can't do.
   - Announcements to Discord, and the app deferring to the relay.
6. **Admin UI.** *Built.* The active room, switching rooms, archived rooms, slots, uploads, Discord settings and sharing links.
7. **Deployment.** *Built, in `deploy/`, with a guide in [HOSTING.md](HOSTING.md); tested in Docker on a PC.* The image (built by the "Relay image" GitHub workflow, since an e2-micro can't compile it), Compose with Caddy, swap, and nightly backups.
   - With three players, limited to a quarter of a CPU and 750 MB, the relay and Universal Tracker used about 340 MB.
   - Still to do: run it on Google Cloud.
8. **Later:** the admin CLI and an optional Discord bot.

Steps 2–4 deliver the graph and deathlink counts without logic. Step 5 adds the Discord announcements.

## Open questions

- **Discord.** Is a webhook enough to start with, or do you want bot commands soon?
- **Archipelago chat.** Should the relay also announce in the game's chat, or only in Discord? The design defaults to Discord only, with chat as an option.

Neither blocks the build; the defaults above apply until decided.
