// The panels the dock can show. Each id doubles as the dockview component
// name, so a saved layout refers to panels by these ids.

import type { Component } from "svelte";
import type { AddPanelOptions, DockviewApi } from "dockview-core";
import ChatPanel from "./panels/ChatPanel.svelte";
import FeedPanel from "./panels/FeedPanel.svelte";
import HintsPanel from "./panels/HintsPanel.svelte";
import ReceivedPanel from "./panels/ReceivedPanel.svelte";
import MapPanel from "./panels/MapPanel.svelte";
import ItemsPanel from "./panels/ItemsPanel.svelte";
import LogicPanel from "./panels/LogicPanel.svelte";
import GraphPanel from "./panels/GraphPanel.svelte";
import OverviewPanel from "./panels/OverviewPanel.svelte";

export interface PanelDef {
  id: string;
  title: string;
  /** What the panel will show; displayed until it is implemented. */
  blurb: string;
  milestone: number;
  component: Component<{ def: PanelDef }>;
}

export const PANELS: PanelDef[] = [
  { id: "map", title: "Map", blurb: "PopTracker pack maps with pins colored by logic.", milestone: 2, component: MapPanel },
  { id: "items", title: "Items", blurb: "The pack's item grid, filled in from received items.", milestone: 2, component: ItemsPanel },
  { id: "logic", title: "In Logic", blurb: "Unchecked locations grouped by region: in logic, sequence break, out of logic.", milestone: 4, component: LogicPanel },
  { id: "chat", title: "Chat", blurb: "Player chat and server messages, with a send box.", milestone: 1, component: ChatPanel },
  { id: "feed", title: "Full Feed", blurb: "Every item sent in the multiworld.", milestone: 1, component: FeedPanel },
  { id: "personal", title: "Personal Feed", blurb: "Only items and hints to or from your slots.", milestone: 1, component: FeedPanel },
  { id: "hints", title: "Hints", blurb: "Sortable table of hints for your slots, with hint status.", milestone: 1, component: HintsPanel },
  { id: "received", title: "Received Items", blurb: "Everything your slots have received, with counts.", milestone: 1, component: ReceivedPanel },
  { id: "overview", title: "Tracker", blurb: "Progress bars for every player and the whole multiworld.", milestone: 5, component: OverviewPanel },
  { id: "graph", title: "Graph", blurb: "Every player's checks or deaths over time, from the room's relay.", milestone: 5, component: GraphPanel },
];

export const panelById = new Map(PANELS.map((p) => [p.id, p]));

/** Where each panel goes in the default layout, relative to earlier ones. */
const DEFAULT_PLACEMENT: Record<string, AddPanelOptions["position"]> = {
  map: undefined,
  logic: { referencePanel: "map", direction: "right" },
  chat: { referencePanel: "map", direction: "below" },
  feed: { referencePanel: "chat", direction: "within" },
  personal: { referencePanel: "chat", direction: "within" },
  hints: { referencePanel: "logic", direction: "within" },
  received: { referencePanel: "chat", direction: "within" },
  items: { referencePanel: "map", direction: "below" },
};

/** Where a panel opened from the menu goes, when that neighbor is open. */
const HOME: Record<string, string> = {
  map: "items",
  items: "map",
  logic: "hints",
  hints: "logic",
  chat: "feed",
  feed: "chat",
  personal: "chat",
  received: "chat",
  overview: "chat",
  graph: "overview",
};

export function addPanel(api: DockviewApi, id: string, position?: AddPanelOptions["position"]) {
  const def = panelById.get(id);
  if (!def) return;
  const existing = api.getPanel(id);
  if (existing) {
    existing.api.setActive();
    return;
  }
  if (!position) {
    const near = [HOME[id], "chat", "logic"].find((p) => p && api.getPanel(p));
    if (near) position = { referencePanel: near, direction: id === "map" ? "above" : id === "items" ? "below" : "within" };
  }
  api.addPanel({ id, component: id, title: def.title, position });
}

export function applyDefaultLayout(api: DockviewApi) {
  api.clear();
  for (const [id, position] of Object.entries(DEFAULT_PLACEMENT)) {
    addPanel(api, id, position);
  }
  for (const id of ["logic", "chat", "map"]) api.getPanel(id)?.api.setActive();
  // Size the splits once the grid has laid out: map area wide, logic list
  // about a third of the width, feeds and item grid shorter than the map.
  requestAnimationFrame(() => {
    const { width, height } = api;
    api.getPanel("logic")?.group.api.setSize({ width: Math.max(300, Math.round(width * 0.3)) });
    // Resizing one group in a column takes space from its neighbor, so set
    // the bottom two and then the map, which absorbs what is left.
    api.getPanel("chat")?.group.api.setSize({ height: Math.round(height * 0.28) });
    api.getPanel("items")?.group.api.setSize({ height: Math.round(height * 0.16) });
    api.getPanel("map")?.group.api.setSize({ height: Math.round(height * 0.56) });
  });
}
