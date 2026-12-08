"""The bridge process: one TCP connection to Brigantine, newline-delimited
JSON both ways, one Universal Tracker core per tracked slot.

Brigantine → bridge, each with an "id" echoed in the reply:
  {"cmd": "track", "key": K, "game", "slot_name", "slot", "team", "slot_data"}
  {"cmd": "update", "key": K, "items": [[item, location, player, flags]...],
   "missing": [location ids], "hints": {location id: status}}
  {"cmd": "explain", "key": K, "location": location id}
  {"cmd": "untrack", "key": K}
  {"cmd": "quit"}
Bridge → Brigantine: first {"type": "hello", ...}, then one reply per request.
"""

from __future__ import annotations

import argparse
import json
import logging
import socket
import time
import traceback
from typing import Any

from . import BRIDGE_VERSION

logger = logging.getLogger("BrigantineBridge")


class Bridge:
    def __init__(self) -> None:
        self.cores: dict[str, Any] = {}
        # Each slot's last UT result, for explaining locations against it.
        self.results: dict[str, Any] = {}
        # Progression items per game, for finding what would unlock a location.
        self.prog_items: dict[str, list] = {}
        # The multiworld UT builds from the Players folder, shared by every
        # slot that needs a YAML.
        self.launch_multiworld = None
        self.launch_error = ""

    # -- helpers --------------------------------------------------------

    def _new_core(self):
        from worlds.tracker.TrackerCore import TrackerCore

        core = TrackerCore(logger, False, False)
        # What UT's generator sets up from host.yaml; UT's error reporting
        # needs it even when generation never runs.
        (
            _yaml_path,
            core.output_format,
            core.hide_excluded,
            core.use_split,
            deferred,
            core.enable_glitched_logic,
            core.sorting_priorities,
            core.sorting_method,
        ) = core._set_host_settings()
        if core.enforce_deferred_connections is None:
            core.enforce_deferred_connections = deferred
        return core

    def _messages(self, core, groups: tuple[str, ...] = ("error", "ut_status")) -> list[str]:
        out = []
        for lines in getattr(core, "log_lines", {}).values():
            for line in lines:
                if line.group.value in groups:
                    out.append(line.location_label)
        return out

    def _ensure_launch_multiworld(self, core) -> None:
        """Generates from the Players folder once, like UT does at start."""
        if self.launch_multiworld is None and not self.launch_error:
            core.run_generator(None, None)
            self.launch_multiworld = core.launch_multiworld
            if self.launch_multiworld is None:
                self.launch_error = core.gen_error or "generation from the Players folder failed"
        core.launch_multiworld = self.launch_multiworld

    # -- commands -------------------------------------------------------

    def track(self, req: dict) -> dict:
        from worlds import AutoWorld

        key = str(req["key"])
        game = req["game"]
        cls = AutoWorld.AutoWorldRegister.world_types.get(game)
        if cls is None:
            return {"ok": False, "error": f"The {game} world is not installed in Archipelago."}
        core = self._new_core()
        core.set_slot_params(game, req["slot"], req["slot_name"], req["team"])
        yamlless = bool(getattr(cls, "ut_can_gen_without_yaml", False))
        if not yamlless:
            self._ensure_launch_multiworld(core)
        try:
            core.initalize_tracker_core(cls, req.get("slot_data") or {})
        except Exception:
            logger.error(traceback.format_exc())
            return {"ok": False, "error": "Universal Tracker failed to set up this slot.", "detail": traceback.format_exc()}
        if core.tracker_disabled:
            return {"ok": False, "error": "The world's author has asked for UT to be disabled for it.", "detail": core.gen_error}
        if core.multiworld is None or core.player_id is None:
            msgs = self._messages(core)
            if not yamlless and self.launch_error:
                msgs.append("Generating from the Players folder failed.")
            return {
                "ok": False,
                "error": " ".join(msgs) or "Universal Tracker could not generate this world.",
                "detail": core.gen_error or self.launch_error,
                "needs_yaml": not yamlless,
            }
        self.cores[key] = core
        return {"ok": True, "yamlless": yamlless}

    def update(self, req: dict) -> dict:
        from BaseClasses import LocationProgressType
        from NetUtils import NetworkItem

        key = str(req["key"])
        core = self.cores.get(key)
        if core is None:
            return {"ok": False, "error": "slot is not tracked"}
        core.set_missing_locations(set(req.get("missing", [])))
        core.set_items_received([NetworkItem(*i) for i in req.get("items", [])])
        core.set_hints({int(k): v for k, v in (req.get("hints") or {}).items()})
        try:
            ret = core.updateTracker()
        except Exception:
            logger.error(traceback.format_exc())
            return {"ok": False, "error": "Universal Tracker failed to compute logic.", "detail": traceback.format_exc()}
        if ret.state is None:
            return {"ok": False, "error": " ".join(self._messages(core)) or "Universal Tracker returned no state."}
        self.results[key] = ret
        world = core.get_current_world()
        mw = core.multiworld
        player = core.player_id
        hinted = {loc.address for loc in ret.hinted_locations}
        hinted |= {int(k) for k in (req.get("hints") or {})}

        def entry(address: int, glitched: bool) -> dict:
            name = world.location_id_to_name.get(address, str(address))
            region = ""
            excluded = False
            try:
                loc = mw.get_location(name, player)
                if loc.parent_region is not None:
                    region = loc.parent_region.name
                excluded = loc.progress_type == LocationProgressType.EXCLUDED
            except Exception:
                pass
            return {
                "id": address,
                "name": name,
                "region": region,
                "glitched": glitched,
                "hinted": address in hinted,
                "excluded": excluded,
            }

        locations = [entry(a, False) for a in core.locations_available]
        locations += [entry(a, True) for a in core.glitched_locations]
        reachable = set(core.locations_available) | set(core.glitched_locations)
        out_of_logic = [
            entry(a, False)
            for a in sorted(set(req.get("missing", [])) - reachable)
            if a in world.location_id_to_name
        ]
        return {
            "ok": True,
            "locations": locations,
            "out_of_logic": out_of_logic,
            "events": list(ret.events),
            "regions": list(ret.in_logic_regions),
            "unconnected": [[e.name, e.parent_region.name if e.parent_region else ""] for e in ret.unconnected_entrances],
            "messages": self._messages(core),
        }

    def untrack(self, req: dict) -> dict:
        self.cores.pop(str(req["key"]), None)
        self.results.pop(str(req["key"]), None)
        return {"ok": True}

    # -- explain ----------------------------------------------------------

    @staticmethod
    def _messages_of(value) -> list:
        """A world's explain output (one JSON message or a list of them) as
        a list of messages, each a list of parts."""
        if not value:
            return []
        if isinstance(value, list) and value and isinstance(value[0], list):
            return value
        return [value]

    @staticmethod
    def _rule_json(rule, state):
        if hasattr(rule, "explain_json"):
            try:
                return rule.explain_json(state)
            except Exception:
                logger.error(traceback.format_exc())
        return None

    def _progression_items(self, world, player: int) -> list:
        game = world.game
        if game not in self.prog_items:
            items = []
            for name in world.item_name_to_id:
                try:
                    item = world.create_item(name)
                except Exception:
                    continue
                if item.advancement:
                    items.append(name)
            self.prog_items[game] = items
        return self.prog_items[game]

    def _frontier(self, region, state, limit: int = 500) -> list[dict]:
        """Walks back from an unreachable region to the entrances that block
        it: those leaving a reachable region whose rule fails."""
        seen = {region}
        todo = [region]
        blocked = []
        while todo and len(seen) < limit:
            r = todo.pop()
            for e in r.entrances:
                src = e.parent_region
                if src is None:
                    continue
                if src.can_reach(state):
                    blocked.append({"name": e.name, "from": src.name, "to": r.name,
                                    "rule": self._rule_json(e.access_rule, state)})
                elif src not in seen:
                    seen.add(src)
                    todo.append(src)
        return blocked

    def _unlocks(self, core, target, state, budget: float) -> tuple[list[str], bool, int]:
        """Progression items that would each, alone, make `target` reachable.
        Tries one more copy of every progression item of the world."""
        mw, player = core.multiworld, core.player_id
        world = core.get_current_world()
        events = [loc for loc in mw.get_locations(player) if not loc.address]
        found: list[str] = []
        deadline = time.monotonic() + budget
        candidates = self._progression_items(world, player)
        for name in candidates:
            if time.monotonic() > deadline:
                return found, False, len(candidates)
            try:
                item = mw.create_item(name, player)
                trial = state.copy()
                trial.collect(item, True)
                trial.sweep_for_advancements(locations=events)
                if target.can_reach(trial):
                    found.append(name)
            except Exception:
                self.trial_errors += 1
                if self.trial_errors == 1:
                    logger.error(traceback.format_exc())
                continue
        return found, True, len(candidates)

    def explain(self, req: dict) -> dict:
        key = str(req["key"])
        core = self.cores.get(key)
        ret = self.results.get(key)
        if core is None or ret is None or ret.state is None:
            return {"ok": False, "error": "Universal Tracker has no results for this slot yet."}
        mw, player = core.multiworld, core.player_id
        world = core.get_current_world()
        address = int(req["location"])
        name = world.location_id_to_name.get(address)
        if name is None:
            return {"ok": False, "error": f"Location {address} is not in this world."}
        try:
            loc = mw.get_location(name, player)
        except Exception:
            return {"ok": False, "error": f"{name} is not part of this slot's world."}
        state, glitches = ret.state, ret.glitches_state
        in_logic = loc.can_reach(state)
        glitched = not in_logic and glitches is not None and loc.can_reach(glitches)
        # Explain against the glitched state when only it reaches the location.
        use = glitches if glitched else state

        rule = []
        if hasattr(world, "explain_rule"):
            try:
                rule = self._messages_of(world.explain_rule(name, use))
            except Exception:
                logger.error(traceback.format_exc())
        if not rule:
            j = self._rule_json(loc.access_rule, use)
            if j:
                rule = [j]

        region = loc.parent_region
        entrances = []
        region_reachable = False
        if region is not None:
            region_reachable = region.can_reach(use)
            for e in region.entrances:
                src = e.parent_region
                try:
                    passes = bool(e.access_rule(use))
                except Exception:
                    passes = False
                entrances.append({
                    "name": e.name,
                    "from": src.name if src else "",
                    "from_reachable": bool(src and src.can_reach(use)),
                    "passes": passes,
                    "rule": self._rule_json(e.access_rule, use),
                })
        try:
            location_rule_passes = bool(loc.access_rule(use))
        except Exception:
            location_rule_passes = False

        self.trial_errors = 0
        started = time.monotonic()
        unlocks, complete, tried = [], True, 0
        if not in_logic:
            unlocks, complete, tried = self._unlocks(core, loc, state, budget=float(req.get("budget", 20)))
        blocked = self._frontier(region, use) if region is not None and not region_reachable else []
        return {
            "ok": True,
            "name": name,
            "in_logic": in_logic,
            "glitched": glitched,
            "rule": rule,
            "rule_passes": location_rule_passes,
            "region": region.name if region else "",
            "region_reachable": region_reachable,
            "entrances": entrances,
            "unlocks": unlocks,
            "unlocks_complete": complete,
            "items_tried": tried,
            "trial_errors": self.trial_errors,
            "seconds": round(time.monotonic() - started, 3),
            "blocked": blocked,
        }

    def handle(self, req: dict) -> dict:
        cmd = req.get("cmd")
        if cmd == "track":
            return self.track(req)
        if cmd == "update":
            return self.update(req)
        if cmd == "untrack":
            return self.untrack(req)
        if cmd == "explain":
            return self.explain(req)
        return {"ok": False, "error": f"unknown command {cmd!r}"}


def versions() -> dict:
    from Utils import __version__ as ap_version

    try:
        from worlds.tracker import UT_VERSION
    except Exception:
        UT_VERSION = None
    return {"bridge_version": BRIDGE_VERSION, "ap_version": ap_version, "ut_version": UT_VERSION}


def serve(port: int, token: str) -> None:
    sock = socket.create_connection(("127.0.0.1", port))
    reader = sock.makefile("r", encoding="utf-8", newline="\n")
    writer = sock.makefile("w", encoding="utf-8", newline="\n")

    def send(obj: dict) -> None:
        writer.write(json.dumps(obj, separators=(",", ":")) + "\n")
        writer.flush()

    hello = {"type": "hello", "token": token}
    try:
        hello.update(versions())
    except Exception as e:
        hello["error"] = f"Universal Tracker is not available: {e}"
    send(hello)
    bridge = Bridge()
    for line in reader:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        if req.get("cmd") == "quit":
            break
        try:
            reply = bridge.handle(req)
        except Exception:
            logger.error(traceback.format_exc())
            reply = {"ok": False, "error": "bridge error", "detail": traceback.format_exc()}
        reply["id"] = req.get("id")
        send(reply)
    sock.close()


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser(prog="Brigantine Bridge")
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--token", required=True)
    args = parser.parse_args(argv)
    try:
        import Utils

        Utils.init_logging("BrigantineBridge", exception_logger="BrigantineBridge")
    except Exception:
        logging.basicConfig(level=logging.INFO)
    logger.info("Brigantine bridge %s starting", BRIDGE_VERSION)
    try:
        serve(args.port, args.token)
    except OSError as e:
        logger.error("connection to Brigantine failed: %s", e)
    logger.info("Brigantine bridge stopped")
