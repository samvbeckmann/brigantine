// Turns the map and In Logic to another slot's game together. With several
// In Logic panels open those are left alone: each has its own player.

import type { PackChoice, Settings } from "./backend";
import type { SlotView } from "./ap/types";
import { pack } from "./pack/store.svelte";
import { logicPanels, logicPickers } from "./panels/logicPanels.svelte";
import { shell } from "./shell.svelte";

const key = (game: string) => game.trim().toLowerCase();

/** The pack for a slot's game: the one used last, else the first made for
 *  it, with its map if it says which version has one. */
export function packFor(settings: Settings, slot: SlotView): PackChoice | null {
  const packs = pack.library?.packs ?? [];
  const game = key(slot.game ?? "");
  if (!game) return null;
  const last = settings.packs_by_game[game];
  if (last && packs.some((p) => p.path === last.path && p.variants.some((v) => v.uid === last.variant))) return last;
  const p = packs.find((p) => key(p.game_name) === game && p.variants.length);
  if (!p) return null;
  const v = p.variants.find((v) => /map/i.test(v.display_name)) ?? p.variants[0];
  return { path: p.path, variant: v.uid };
}

const onlyLogic = () => (logicPanels.size === 1 ? [...logicPanels][0] : null);

/** Whether showing a slot's game would change anything. */
export function canShow(settings: Settings, slot: SlotView): boolean {
  if (slot.status.state !== "connected") return false;
  const logic = onlyLogic();
  return (!!logic && logic[1] !== slot.id) || (pack.bound !== slot.id && !!packFor(settings, slot));
}

export async function showGame(settings: Settings, slot: SlotView) {
  const logic = onlyLogic();
  if (logic) logicPickers.get(logic[0])?.(slot.name);
  if (pack.bound === slot.id) return;
  const choice = packFor(settings, slot);
  if (!choice) return;
  // Two slots can play the same game: then the open pack only changes slot.
  if (key(pack.view?.info.game_name ?? "") !== key(slot.game ?? "")) await shell.openPack(choice);
  if (pack.view && key(pack.view.info.game_name) === key(slot.game ?? "") && pack.bound !== slot.id) await pack.bind(slot.id);
}
