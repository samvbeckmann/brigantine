"""Tests the bridge's explanations and counts against small made-up worlds,
without Archipelago: python -m unittest discover bridge/tests/tests
"""

import collections
import importlib.util
import sys
import types
import unittest
from pathlib import Path
from types import SimpleNamespace as Obj


def load_bridge():
    """The bridge module, with stand-ins for what it takes from Archipelago."""
    package = types.ModuleType("brigantine_bridge")
    package.__path__ = []
    package.BRIDGE_VERSION = 0
    base = types.ModuleType("BaseClasses")
    base.ItemClassification = Obj(progression=1)
    base.LocationProgressType = Obj(EXCLUDED="excluded")
    sys.modules.update({"brigantine_bridge": package, "BaseClasses": base})
    path = Path(__file__).parents[1] / "brigantine_bridge" / "bridge.py"
    spec = importlib.util.spec_from_file_location("brigantine_bridge.bridge", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


bridge = load_bridge()

WEAPON, PICTOS = "Progressive Weapon Upgrade", "Progressive Pictos Upgrade"
ROCK, PAINTED = "Progressive Rock", "Painted Power"
# UT's name for the item that stands for playing out of logic.
BREAK = "Sequence Break"
POOL = {WEAPON: 32, PICTOS: 32, ROCK: 5, PAINTED: 1, **dict.fromkeys("ABCDEF", 1)}


class State:
    """An Archipelago CollectionState, as far as the bridge uses it."""

    def __init__(self, items=(), regions=()):
        self.items = collections.Counter(items)
        self.regions = regions
        self.reachable_regions = {1: set()}
        self.stale = True

    def copy(self):
        return State(self.items, self.regions)

    def collect(self, item, _prevent_sweep=True):
        self.items[item.name] += 1
        self.stale = True

    def count(self, name, _player):
        return self.items[name]

    def has(self, name, _player, count=1):
        return self.items[name] >= count

    def has_all_counts(self, counts, _player):
        return all(self.items[name] >= n for name, n in counts.items())

    def sweep_for_advancements(self, locations):
        for loc in locations:
            if loc.can_reach(self):
                self.collect(loc.item)


class Region:
    def __init__(self, name, rule):
        self.name = name
        self.rule = rule

    def can_reach(self, state):
        # As Archipelago does: worked out once, until an item is collected.
        if state.stale:
            state.stale = False
            state.reachable_regions[1] = {r for r in state.regions if r.rule(state)}
        return self in state.reachable_regions[1]


def has(*names):
    return lambda s: all(s.has(n, 1) for n in names)


def gear(count):
    """Wanted by the logic, but a sequence break does without."""
    return lambda s: s.has_all_counts({WEAPON: count, PICTOS: count}, 1) or s.has(BREAK, 1)


def spot(region, rule, address, **more):
    return Obj(
        name=f"Check {address}", address=address, item=None, locked=False, parent_region=region, access_rule=rule,
        progress_type="default", can_reach=lambda s: region.can_reach(s) and rule(s), **more,
    )


def make(rules, have=(), region=lambda s: True, regions=(), events=()):
    """A bridge tracking one slot, whose checks 1, 2, … have the given rules."""
    home = Region("Sky", region)
    everywhere = [home, *regions]
    spots = [spot(home, rule, i) for i, rule in enumerate(rules, 1)]
    event_spots = [
        Obj(name=f"{name} spot", address=None, item=Obj(name=name, player=1, advancement=True), locked=True, can_reach=rule)
        for name, rule in events
    ]

    def create_item(name, _player):
        if name not in POOL and name not in dict(events):
            raise KeyError(name)
        return Obj(name=name, classification=0)

    multiworld = Obj(
        itempool=[Obj(name=n, player=1, advancement=True) for n, count in POOL.items() for _ in range(count)],
        get_locations=lambda _p: [*spots, *event_spots],
        get_location=lambda name, _p: next(s for s in spots if s.name == name),
        get_regions=lambda _p: everywhere,
        get_region=lambda name, _p: next(r for r in everywhere if r.name == name),
        create_item=create_item,
    )
    world = Obj(
        location_id_to_name={s.address: s.name for s in spots},
        item_name_to_id={n: i for i, n in enumerate(POOL)},
    )
    state = State(have, everywhere)
    glitched = state.copy()
    glitched.items[BREAK] += 1
    b = bridge.Bridge()
    b.cores["k"] = Obj(
        multiworld=multiworld, player_id=1, get_current_world=lambda: world, hide_excluded=False, ignored_locations=[],
        missing_locations=[s.address for s in spots], locations_available=[s.address for s in spots if s.can_reach(state.copy())],
    )
    b.results["k"] = Obj(state=state, glitches_state=glitched)
    return b, spots


def ways(found):
    """Ways as a set, since their order can differ when they are as long: each
    has its items as (name, count, how many of them even breaks need)."""
    return None if found is None else {frozenset((n["name"], n["count"], n["hard"]) for n in way) for way in found}


def way(*names):
    return frozenset((n, 1, 1) for n in names)


class Explain(unittest.TestCase):
    def explain(self, rule, have=(), **world):
        b, _ = make([rule], have, **world)
        result = b.explain({"key": "k", "location": 1})
        self.assertTrue(result["ok"], result)
        return result

    def assert_rule(self, rule, *expected, **world):
        result = self.explain(rule, **world)
        self.assertEqual(ways(result["rule_ways"]), set(expected))
        return result

    def test_each_way(self):
        self.assert_rule(lambda s: has("A", "B")(s) or has("C")(s), way("C"), way("A", "B"))
        self.assert_rule(lambda s: has("A")(s) or has("B")(s), way("A"), way("B"))
        self.assert_rule(
            lambda s: s.has(PAINTED, 1) and (has("A", "B")(s) or has("C")(s)), way("C", PAINTED), way("A", "B", PAINTED)
        )

    def test_says_when_there_are_more(self):
        result = self.explain(lambda s: sum(s.has(x, 1) for x in "ABCDEF") >= 2)
        self.assertTrue(result["rule_more"])
        self.assertTrue(all(len(w) == 2 for w in result["rule_ways"]))

    def test_nothing_to_find(self):
        for rule in (lambda s: True, has("Not in the pool")):
            self.assertIsNone(self.explain(rule)["rule_ways"])

    def test_region_apart_from_rule(self):
        result = self.explain(lambda s: True, region=lambda s: has("A")(s) or has("B")(s))
        self.assertEqual(ways(result["region_ways"]), {way("A"), way("B")})
        self.assertIsNone(result["rule_ways"])

    def test_what_breaks_can_skip(self):
        result = self.assert_rule(
            lambda s: s.has(PAINTED, 1) and gear(29)(s),
            frozenset({(PAINTED, 1, 1), (PICTOS, 26, 0), (WEAPON, 25, 0)}),
            have={ROCK: 1, WEAPON: 4, PICTOS: 3},
            region=lambda s: s.has(ROCK, 1, 5),
        )
        self.assertEqual(ways(result["region_ways"]), {frozenset({(ROCK, 4, 4)})})
        self.assert_rule(lambda s: s.has(ROCK, 1, 4) or (s.has(ROCK, 1, 2) and s.has(BREAK, 1)), frozenset({(ROCK, 4, 2)}))

    def test_what_breaks_can_skip_differs_by_way(self):
        def region(s):
            return (has("A")(s) and (has(PAINTED)(s) or has(BREAK)(s))) or (has("C")(s) and gear(9)(s))

        result = self.explain(lambda s: True, {WEAPON: 4, PICTOS: 3}, region=region)
        self.assertEqual(
            ways(result["region_ways"]),
            {frozenset({("A", 1, 1), (PAINTED, 1, 0)}), frozenset({("C", 1, 1), (PICTOS, 6, 0), (WEAPON, 5, 0)})},
        )

    def test_regions_a_rule_names(self):
        town = Region("Lumiere", lambda s: has("A")(s) or has("B")(s))
        both = self.assert_rule(lambda s: town.can_reach(s) and "Lumiere" and has("C")(s), way("C"), regions=[town])
        self.assertEqual([r["name"] for r in both["rule_regions"] if r["required"]], ["Lumiere"])
        either = self.assert_rule(
            lambda s: ("Lumiere" and town.can_reach(s)) or has("C")(s), way("A"), way("B"), way("C"), regions=[town]
        )
        self.assertFalse([r for r in either["rule_regions"] if r["required"]])

    def test_events(self):
        boss = [("Boss", has("A"))]
        needed = self.assert_rule(has("Boss", "C"), way("A", "C"), events=boss)
        self.assertEqual([i["name"] for i in needed["rule_items"] if i["required"]], ["Boss"])
        self.assert_rule(lambda s: has("Boss")(s) or has("C")(s), way("A"), way("C"), events=boss)


class Opens(unittest.TestCase):
    RULES = [has("A"), has("A"), has("A", "B"), has("Boss"), lambda s: True]

    def opens(self, item, change=None, **world):
        b, spots = make(self.RULES, events=[("Boss", has("B"))], **world)
        if change:
            change(b.cores["k"], spots)
        return b.opens({"key": "k", "item": item})

    def test_counts_what_becomes_reachable(self):
        self.assertEqual(self.opens("A")["opens"], 2)
        # Through the event it leads to.
        self.assertEqual(self.opens("B")["opens"], 1)
        self.assertEqual(self.opens("B", have=["A"])["opens"], 2)
        self.assertEqual(self.opens("C")["opens"], 0)

    def test_leaves_out_what_is_not_to_do(self):
        self.assertEqual(self.opens("A", lambda core, _: core.missing_locations.remove(1))["opens"], 1)
        self.assertEqual(self.opens("A", lambda core, _: core.ignored_locations.append(1))["opens"], 1)

        def exclude(core, spots):
            core.hide_excluded = True
            spots[0].progress_type = "excluded"

        self.assertEqual(self.opens("A", exclude)["opens"], 1)

    def test_changes_nothing(self):
        b, _ = make(self.RULES)
        for _ in range(2):
            self.assertEqual(b.opens({"key": "k", "item": "A"})["opens"], 2)

    def test_unknown_item_or_slot(self):
        self.assertFalse(self.opens("Not in the pool")["ok"])
        self.assertFalse(bridge.Bridge().opens({"key": "k", "item": "A"})["ok"])


if __name__ == "__main__":
    unittest.main()
