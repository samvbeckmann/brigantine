"""The bridge process: one TCP connection to Brigantine, newline-delimited
JSON both ways, one Universal Tracker core per tracked slot.

Brigantine → bridge, each with an "id" echoed in the reply:
  {"cmd": "track", "key": K, "game", "slot_name", "slot", "team", "slot_data"}
  {"cmd": "update", "key": K, "items": [[item, location, player, flags]...],
   "missing": [location ids], "hints": {location id: status}}
  {"cmd": "explain", "key": K, "location": location id}
  {"cmd": "opens", "key": K, "item": item name}
  {"cmd": "untrack", "key": K}
  {"cmd": "position_key", "game", "slot", "team"}
  {"cmd": "position", "game", "map": map index, "value": data storage value}
  {"cmd": "quit"}
Bridge → Brigantine: first {"type": "hello", ...}, then one reply per request.
"""

from __future__ import annotations

import argparse
import functools
import json
import logging
import socket
import time
import traceback
import types
from typing import Any

from . import BRIDGE_VERSION

logger = logging.getLogger("BrigantineBridge")


class Bridge:
    def __init__(self) -> None:
        self.cores: dict[str, Any] = {}
        # Each slot's last UT result, for explaining locations against it.
        self.results: dict[str, Any] = {}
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
        # Checked locations too, with their regions, for listing them done:
        # the ones the server says are checked.
        checked = [entry(a, False) for a in req.get("checked", []) if a in world.location_id_to_name]
        # Go mode: the world's completion condition holds with what the slot
        # has, in logic ("in") or only with sequence breaks ("break").
        def goal_met(s) -> bool:
            try:
                return s is not None and bool(mw.completion_condition[player](s))
            except Exception:
                return False

        goal = "in" if goal_met(ret.state) else "break" if goal_met(getattr(ret, "glitches_state", None)) else None
        return {
            "ok": True,
            "goal": goal,
            "locations": locations,
            "out_of_logic": out_of_logic,
            "checked": checked,
            "events": list(ret.events),
            "regions": list(ret.in_logic_regions),
            "unconnected": [[e.name, e.parent_region.name if e.parent_region else ""] for e in ret.unconnected_entrances],
            "messages": self._messages(core),
        }

    def untrack(self, req: dict) -> dict:
        self.cores.pop(str(req["key"]), None)
        self.results.pop(str(req["key"]), None)
        return {"ok": True}

    # -- player position ---------------------------------------------------
    # Worlds can show where the player is (UT's tracker_world
    # "location_setting_key" and "location_icon_coords"). Both are on the
    # world class, so they work even when UT cannot generate the slot.

    @staticmethod
    def _tracker_world(game: str) -> dict:
        from worlds import AutoWorld

        cls = AutoWorld.AutoWorldRegister.world_types.get(game)
        tw = getattr(cls, "tracker_world", None) if cls else None
        return tw if isinstance(tw, dict) else {}

    def position_key(self, req: dict) -> dict:
        tw = self._tracker_world(req["game"])
        key = tw.get("location_setting_key")
        if not isinstance(key, str) or not callable(tw.get("location_icon_coords")):
            return {"ok": True, "key": None}
        return {"ok": True, "key": key.format(player=req["slot"], team=req["team"])}

    def position(self, req: dict) -> dict:
        return {"ok": True, "points": position_points(self._tracker_world(req["game"]), req["map"], req.get("value"))}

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

    # Universal Tracker's own item for crossings the logic only paces: never
    # a requirement to report.
    SEQUENCE_BREAK = "Sequence Break"

    @staticmethod
    def _rule_refs(rule, limit: int = 5000) -> set[str]:
        """Every string a rule could be checking: the constants of its code,
        what its closures and defaults hold, and the module-level names it
        reads, through nested rules (add_rule chains them in closures)."""
        found: set[str] = set()
        seen: set[int] = set()
        todo = [rule]
        while todo and len(seen) < limit:
            o = todo.pop()
            if id(o) in seen:
                continue
            seen.add(id(o))
            if isinstance(o, str):
                found.add(o)
            elif isinstance(o, (list, tuple, set, frozenset)):
                todo.extend(o)
            elif isinstance(o, dict):
                todo.extend(o.keys())
                todo.extend(o.values())
            elif isinstance(o, types.CodeType):
                todo.extend(o.co_consts)
            elif isinstance(o, functools.partial):
                todo.extend((o.func, *o.args, *o.keywords.values()))
            elif isinstance(o, types.MethodType):
                todo.append(o.__func__)
            elif isinstance(o, types.FunctionType):
                todo.append(o.__code__)
                todo.extend(o.__defaults__ or ())
                for cell in o.__closure__ or ():
                    try:
                        todo.append(cell.cell_contents)
                    except ValueError:  # an empty cell
                        pass
                for name in o.__code__.co_names:
                    g = o.__globals__.get(name)
                    if isinstance(g, (str, list, tuple, frozenset, types.FunctionType)):
                        todo.append(g)
        return found

    def _pool(self, core, state) -> dict[str, int]:
        """The progression items this slot does not have yet, with counts:
        what the rest of the seed could still give it."""
        mw, player = core.multiworld, core.player_id
        counts: dict[str, int] = {}
        for item in mw.itempool:
            if item.player == player and item.advancement and item.name != self.SEQUENCE_BREAK:
                counts[item.name] = counts.get(item.name, 0) + 1
        for loc in mw.get_locations(player):
            item = loc.item
            if loc.address and item is not None and item.player == player and item.advancement:
                counts.setdefault(item.name, 0)
        return {n: c - state.count(n, player) for n, c in counts.items() if c > state.count(n, player)}

    def _needs(self, core, state, test, deadline: float, pool: dict[str, int]) -> tuple[dict[str, int] | None, bool]:
        """One small set of items that, added to `state`, makes `test` pass:
        start from everything in `pool`, then drop each item (or lower its
        count) while the test still passes. None when even everything is not
        enough. The flag is False when time ran out (the set still works, it
        may just not be the smallest)."""
        mw, player = core.multiworld, core.player_id
        events = [loc for loc in mw.get_locations(player) if not loc.address]

        def passes(extra: dict[str, int]) -> bool:
            trial = state.copy()
            for name, n in extra.items():
                for _ in range(n):
                    trial.collect(mw.create_item(name, player), True)
            trial.sweep_for_advancements(locations=events)
            try:
                return bool(test(trial))
            except Exception:
                return False

        extra = dict(pool)
        if not passes(extra):
            return None, True
        complete = True
        # Biggest stacks first: they are the likeliest to be mostly unneeded.
        for name in sorted(extra, key=lambda n: (-extra[n], n)):
            if time.monotonic() > deadline:
                complete = False
                break
            have = extra[name]
            extra[name] = 0
            if passes(extra):
                continue
            lo, hi = 1, have  # hi passes, lo - 1 does not
            while lo < hi:
                mid = (lo + hi) // 2
                extra[name] = mid
                if passes(extra):
                    hi = mid
                else:
                    lo = mid + 1
            extra[name] = hi
        return {n: c for n, c in sorted(extra.items()) if c}, complete

    # How many different ways to list for one requirement, and how long to
    # look for others once the first is known.
    MAX_WAYS = 3
    WAYS_SECONDS = 1.5

    def _ways(self, core, state, glitches, test, deadline: float) -> tuple[list[list[dict]] | None, bool, bool]:
        """The different sets of items that would make `test` pass, smallest
        first: find one, then look again with less of each of its items than
        it uses, which only another way can get by with. Each item says how
        many of it (`hard`) even sequence breaks (the `glitches` state)
        cannot do without: the rest only puts it in logic. Returns the ways
        (None when nothing left in the seed passes), whether there are or
        may be more than listed, and whether the first search finished."""
        pool = self._pool(core, state)
        first, complete = self._needs(core, state, test, deadline, pool)
        if first is None:
            return None, False, True
        ways, more = [first], not complete
        stop = min(deadline, time.monotonic() + self.WAYS_SECONDS)
        # Each entry: the most of some items allowed, and the way found so.
        queue: list[tuple[dict[str, int], dict[str, int]]] = [({}, first)] if complete else []
        tried: set[frozenset] = set()
        while queue and not more:
            caps, way = queue.pop(0)
            for name, count in way.items():
                if time.monotonic() > stop:
                    more = True
                    break
                less = {**caps, name: count - 1}
                key = frozenset(less.items())
                if key in tried:
                    continue
                tried.add(key)
                other, finished = self._needs(
                    core, state, test, stop, {n: min(c, less.get(n, c)) for n, c in pool.items()}
                )
                if other is None:
                    continue
                if not finished:
                    more = True
                    break
                queue.append((less, other))
                if other not in ways:
                    if len(ways) == self.MAX_WAYS:
                        more = True
                        break
                    ways.append(other)
        ways.sort(key=lambda w: (sum(w.values()), len(w)))
        listed = []
        for way in ways:
            hard = None
            if glitches is not None:
                hard, _ = self._needs(core, glitches, test, deadline, way)
            listed.append([{"name": n, "count": c, "hard": c if hard is None else hard.get(n, 0)} for n, c in way.items()])
        return listed, more, complete

    def _required_refs(self, core, state, rule, events: list[str], regions: list) -> tuple[set[str], list]:
        """Which of the rule's event items and unreached regions it cannot do
        without: those it still fails without when it has everything else the
        seed could give. The others are only one way among several."""
        mw, player = core.multiworld, core.player_id
        spots = [loc for loc in mw.get_locations(player) if not loc.address]

        def full(without: str | None = None):
            trial = state.copy()
            for name, n in self._pool(core, state).items():
                for _ in range(n):
                    trial.collect(mw.create_item(name, player), True)
            trial.sweep_for_advancements(
                locations=[s for s in spots if s.item is None or s.item.name != without]
            )
            return trial

        def fails(trial) -> bool:
            try:
                return not rule(trial)
            except Exception:
                return False

        need_items = {name for name in events if fails(full(name))}
        need_regions = []
        for region in regions:
            trial = full()
            if region.can_reach(trial):  # also brings its regions up to date
                trial.reachable_regions[player].discard(region)
                if fails(trial):
                    need_regions.append(region)
        return need_items, need_regions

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
        started = time.monotonic()
        deadline = started + float(req.get("budget", 20))

        def reach(target) -> tuple[bool, bool]:
            """In logic, and reachable with sequence breaks."""
            ok = bool(target.can_reach(state))
            return ok, ok or (glitches is not None and bool(target.can_reach(glitches)))

        def rule_passes(s) -> bool:
            try:
                return s is not None and bool(loc.access_rule(s))
            except Exception:
                return False

        in_logic = loc.can_reach(state)
        glitched = not in_logic and glitches is not None and loc.can_reach(glitches)

        # The world's own words for its rule, when it has them.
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

        # Requirement 1: reaching the location's region.
        region = loc.parent_region
        region_ok, region_break = reach(region) if region is not None else (True, True)
        region_ways, region_more, region_complete = None, False, True
        if region is not None and not region_ok:
            region_ways, region_more, region_complete = self._ways(core, state, glitches, region.can_reach, deadline)

        # Requirement 2: the location's own rule, as the items and regions it
        # names. Items that a fixed location gives say where they come from.
        refs = self._rule_refs(loc.access_rule)
        refs.discard(self.SEQUENCE_BREAK)
        item_names = set(world.item_name_to_id)
        source: dict[str, str] = {}
        for other in mw.get_locations(player):
            it = other.item
            if it is not None and it.player == player and it.name in refs and (other.locked or not other.address):
                source.setdefault(it.name, other.name)
                item_names.add(it.name)
        passes_now = rule_passes(state)
        items = []
        for ref in sorted(refs & item_names):
            have = state.count(ref, player)
            alone = False
            if not passes_now and have == 0:
                trial = state.copy()
                trial.collect(mw.create_item(ref, player), True)
                alone = rule_passes(trial)
            items.append({"name": ref, "have": have, "from": source.get(ref), "alone": alone, "required": False})
        region_names = {r.name for r in mw.get_regions(player)}
        regions = []
        for ref in sorted(refs & region_names):
            ok, brk = reach(mw.get_region(ref, player))
            regions.append({"name": ref, "in_logic": ok, "glitched": brk, "required": False})
        # The names alone do not tell how many of each the rule wants, nor
        # which go together: work out the sets of items that would pass it.
        # Regions it cannot do without are named instead of the way to them.
        rule_ways, rule_more, rule_complete = None, False, True
        if not passes_now:
            needed_items, needed_regions = self._required_refs(
                core,
                state,
                rule_passes,
                [i["name"] for i in items if i["from"] and not i["have"]],
                [mw.get_region(r["name"], player) for r in regions if not r["in_logic"]],
            )
            for i in items:
                i["required"] = i["name"] in needed_items
            for r in regions:
                r["required"] = any(r["name"] == n.name for n in needed_regions)

            def passes_there(s) -> bool:
                for r in needed_regions:
                    r.can_reach(s)
                    s.reachable_regions[player].add(r)
                return rule_passes(s)

            rule_ways, rule_more, rule_complete = self._ways(core, state, glitches, passes_there, deadline)

        return {
            "ok": True,
            "name": name,
            "in_logic": in_logic,
            "glitched": glitched,
            "rule": rule,
            "region": region.name if region else "",
            "region_in_logic": region_ok,
            "region_glitched": region_break,
            "region_ways": region_ways,
            "region_more": region_more,
            "rule_passes": passes_now,
            "rule_glitched": passes_now or rule_passes(glitches),
            "rule_items": items,
            "rule_regions": regions,
            "rule_ways": rule_ways,
            "rule_more": rule_more,
            "complete": region_complete and rule_complete,
            "seconds": round(time.monotonic() - started, 3),
        }

    # -- opens --------------------------------------------------------------

    def opens(self, req: dict) -> dict:
        """How many more missing locations would be in logic with one more of
        an item, by the same steps as UT's update."""
        from BaseClasses import ItemClassification, LocationProgressType

        key = str(req["key"])
        core = self.cores.get(key)
        ret = self.results.get(key)
        if core is None or ret is None or ret.state is None:
            return {"ok": False, "error": "Universal Tracker has no results for this slot yet."}
        mw, player = core.multiworld, core.player_id
        started = time.monotonic()
        try:
            item = mw.create_item(req["item"], player)
        except Exception:
            return {"ok": False, "error": f"{req['item']} is not an item of this world."}
        # The room's word that it is progression goes over the generated one.
        item.classification |= ItemClassification.progression
        state = ret.state.copy()
        state.collect(item, True)
        spots = list(mw.get_locations(player))
        state.sweep_for_advancements(locations=[loc for loc in spots if not loc.address])
        wanted = set(core.missing_locations) - set(core.locations_available) - set(core.ignored_locations)
        count = 0
        for loc in spots:
            if not isinstance(loc.address, int) or loc.address not in wanted:
                continue
            if core.hide_excluded and loc.progress_type == LocationProgressType.EXCLUDED:
                continue
            count += bool(loc.can_reach(state))
        return {"ok": True, "opens": count, "seconds": round(time.monotonic() - started, 3)}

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
        if cmd == "opens":
            return self.opens(req)
        if cmd == "position_key":
            return self.position_key(req)
        if cmd == "position":
            return self.position(req)
        return {"ok": False, "error": f"unknown command {cmd!r}"}


def position_points(tracker_world: dict, map_index: int, value) -> list[dict]:
    """What the world's location_icon_coords gives for one map, as UT draws
    it: one (x, y, icon) or a list of them; a negative coordinate or None
    hides the icon. The value is "" when the key has never been set."""
    fn = tracker_world.get("location_icon_coords")
    if not callable(fn):
        return []
    ret = fn(map_index, "" if value is None else value)
    if not ret:
        return []
    if not isinstance(ret, list):
        ret = [ret]
    points = []
    for x, y, icon in ret:
        if x >= 0 and y >= 0:
            points.append({"x": x, "y": y, "icon": icon or ""})
    return points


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
