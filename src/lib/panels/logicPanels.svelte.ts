// The open In Logic panels and the slot each one shows. Several can be open,
// one per player, so each can tell which slots the others already show.

import { SvelteMap } from "svelte/reactivity";
import type { SlotId } from "../ap/types";

export const logicPanels = new SvelteMap<string, SlotId | null>();
