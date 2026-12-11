"""Brigantine bridge: lets the Brigantine tracker use Universal Tracker's
logic. Brigantine starts it with

    ArchipelagoLauncher.exe "Brigantine Bridge" -- --port N --token T

and it connects back to Brigantine on 127.0.0.1:N. It never connects to an
Archipelago server itself; Brigantine forwards what it already knows.
"""

from worlds.AutoWorld import World
from worlds.LauncherComponents import Component, Type, components

BRIDGE_VERSION = 3


def launch_bridge(*args: str) -> None:
    from .bridge import main

    main(list(args))


class BrigantineBridgeWorld(World):
    """Not a game: registered only so Archipelago loads this apworld."""

    game = "Brigantine Bridge"
    hidden = True
    item_name_to_id = {}
    location_name_to_id = {}


components.append(
    Component(
        "Brigantine Bridge",
        None,
        func=launch_bridge,
        component_type=getattr(Type, "HIDDEN", Type.TOOL),
        description="Universal Tracker logic for the Brigantine tracker. Started by Brigantine.",
    )
)
