# Brigantine

A Windows desktop app for playing [Archipelago](https://archipelago.gg) multiworlds. It puts your chat, items, hints, maps and logic in one window, for as many slots as you like.

**[Download the latest version](https://github.com/samvbeckmann/brigantine/releases/latest)** (get the file ending in `-setup.exe`)

![Brigantine showing the item feed beside the checks in logic](docs/images/feed-and-logic.jpg)

## What it does

- **Chat, items and hints.** A text client with a feed of every item sent, one of just yours, and a sortable list of hints that marks the ones you can do now.
- **Maps.** Runs [PopTracker](https://github.com/black-sliver/PopTracker) packs, filled in from your game as you play.
- **Logic.** Lists the checks you can reach, and what's missing for the ones you can't, and tells you when your goal is within reach, using [Universal Tracker](https://github.com/FarisTheAncient/Archipelago).
- **Everyone's progress.** Shows how far along each player is.
- **Your layout.** Panels can be dragged, tabbed, split and closed.

## Getting started

You need 64-bit Windows 10 or 11.

1. **Install Brigantine** with the setup file from the [latest release](https://github.com/samvbeckmann/brigantine/releases/latest). It isn't code-signed yet, so Windows may warn that it doesn't recognize the app. If you downloaded it from this page, choose **More info ▸ Run anyway**.
2. **Join your room.** Type the room's address, your slot name and the password, if there is one, in the bar at the top.

That's enough for chat, items and hints. The app's **Getting started** list walks you through the rest and ticks off what you already have:

3. **For logic,** install [Archipelago](https://github.com/ArchipelagoMW/Archipelago/releases/latest) 0.6.2 or newer, then put `tracker.apworld` from [Universal Tracker](https://github.com/FarisTheAncient/Archipelago/releases/latest) in its `custom_worlds` folder. If your game's world is a separate `.apworld`, it goes there too. Brigantine then offers to add its own small bridge file. Some games also need the YAML you sent in for the room, in Archipelago's `Players` folder.
4. **For a map,** drop a PopTracker pack's `.zip` on the window. Packs you already use with PopTracker show up by themselves. PopTracker's page says [where to find packs](https://github.com/black-sliver/PopTracker#supportedtested-packs).

![The Getting started list in Brigantine](docs/images/getting-started.jpg)

## Good to know

- **Not every game has everything.** Maps need a pack, and logic needs a world that Universal Tracker supports. Brigantine has been played with only a handful of games so far, so if a check looks wrong, compare it with PopTracker or Universal Tracker and [report it](https://github.com/samvbeckmann/brigantine/issues).
- **What it connects to.** Your Archipelago room, GitHub to look for updates (you can turn that off), and a web tracker or relay if you add one. Updates install only when you click **Update**.
- **Packs are other people's code.** Brigantine keeps their scripts away from your files, but only use packs you trust.
- **Your settings** are in `%APPDATA%\Brigantine`.

## The relay (optional)

A Brigantine Relay is a small server that stays in your room while nobody has the app open. It records everyone's checks, items and deaths, adds graphs, can tell your chat or Discord when new checks open up or someone can reach their goal, and gives players a web page to look at. You don't need one to use Brigantine. If someone in your group runs one, paste their link in the **Room** menu. To run your own, see [Hosting the relay](docs/HOSTING.md).

## Problems and ideas

[Open an issue](https://github.com/samvbeckmann/brigantine/issues) with your Brigantine version (at the bottom of Options), the game, and what you expected to see. Please leave out room passwords and relay links.

To build it yourself, see [Working on Brigantine](docs/DEVELOPMENT.md).

## License

[MIT](LICENSE). Brigantine reads PopTracker packs according to PopTracker's published format documentation, and it does not include any PopTracker source code (PopTracker itself is GPL-3).
