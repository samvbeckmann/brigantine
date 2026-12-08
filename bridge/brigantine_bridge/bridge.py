"""The bridge process: one TCP connection to Brigantine, newline-delimited
JSON both ways, one Universal Tracker core per tracked slot.

Brigantine → bridge, each with an "id" echoed in the reply:
  {"cmd": "track", "key": K, "game", "slot_name", "slot", "team", "slot_data"}
  {"cmd": "update", "key": K, "items": [[item, location, player, flags]...],
   "missing": [location ids], "hints": {location id: status}}
  {"cmd": "untrack", "key": K}
  {"cmd": "quit"}
Bridge → Brigantine: first {"type": "hello", ...}, then one reply per request.
"""

from __future__ import annotations

import argparse
import json
import logging
import socket
import traceback
from typing import Any

from . import BRIDGE_VERSION

logger = logging.getLogger("BrigantineBridge")


class Bridge:
    def __init__(self) -> None:
        self.cores: dict[str, Any] = {}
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
        world = core.get_current_world()
        mw = core.multiworld
        player = core.player_id
        hinted = {loc.address for loc in ret.hinted_locations}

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
        return {
            "ok": True,
            "locations": locations,
            "events": list(ret.events),
            "regions": list(ret.in_logic_regions),
            "unconnected": [[e.name, e.parent_region.name if e.parent_region else ""] for e in ret.unconnected_entrances],
            "messages": self._messages(core),
        }

    def untrack(self, req: dict) -> dict:
        self.cores.pop(str(req["key"]), None)
        return {"ok": True}

    def handle(self, req: dict) -> dict:
        cmd = req.get("cmd")
        if cmd == "track":
            return self.track(req)
        if cmd == "update":
            return self.update(req)
        if cmd == "untrack":
            return self.untrack(req)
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
