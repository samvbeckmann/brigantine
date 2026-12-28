// How a check stands, from Universal Tracker's logic and the pack's rules.
// The map's popups and In Logic both go by this, so they always agree.

import { Level, type PackLocationLevels } from "./pack/types";
import type { StateKind } from "./ui/StateIcon.svelte";
import type { SlotLogic, UtLocation } from "./ut/types";

/** An unchecked check's standing in one logic. */
export type Stand = "in" | "break" | "out";

/** What the rules below need of a slot's logic. */
export type Logic = Pick<SlotLogic, "locations" | "out_of_logic" | "checked">;

/** A level (see Level) as the state its icon shows. */
export function levelKind(level: number): StateKind {
  if (level === Level.Cleared) return "done";
  if (level >= Level.Normal) return "in";
  if (level === Level.SequenceBreak || level === Level.Partial) return "break";
  if (level === Level.Inspect) return "inspect";
  return "out";
}

/** The same as a standing: a check that can only be looked at is out. */
export function levelStand(level: number): Stand {
  const kind = levelKind(level);
  return kind === "break" ? "break" : kind === "out" || kind === "inspect" ? "out" : "in";
}

/** Universal Tracker's level for each unchecked check. */
export function utLevels(logic: Logic | null | undefined): Map<number, number> {
  const m = new Map<number, number>();
  for (const l of logic?.locations ?? []) m.set(l.id, l.glitched ? Level.SequenceBreak : Level.Normal);
  for (const l of logic?.out_of_logic ?? []) m.set(l.id, Level.None);
  return m;
}

/** A check's level from Universal Tracker's, where that is the logic in use,
 *  and the pack's. The pack's own sequence breaks stay. Undefined when
 *  neither rates it. */
export function checkLevel(ut: number | undefined, pack: number | undefined): number | undefined {
  if (ut === Level.None && pack !== undefined && levelKind(pack) === "break") return pack;
  return ut ?? pack;
}

/** The checks a slot's options exclude from holding anything needed. */
export function excludedIds(logic: Logic | null | undefined): Set<number> {
  const all = [...(logic?.locations ?? []), ...(logic?.out_of_logic ?? []), ...(logic?.checked ?? [])];
  return new Set(all.filter((l) => l.excluded).map((l) => l.id));
}

export interface OpenCheck extends UtLocation {
  out: boolean;
  /** The pack's section to explain it with. */
  section?: number;
  /** The pack has no section for it. */
  unmapped?: boolean;
}

/** Every unchecked check with its standing: rated by the pack's rules
 *  (`byPack`), or by Universal Tracker. `rated` is the pack's rating, for the
 *  slot it tracks only. `unmapped` adds the checks the pack leaves out. */
export function openChecks(
  logic: Logic | null | undefined,
  rated: PackLocationLevels | null,
  { byPack = false, unmapped = false } = {},
): OpenCheck[] {
  const inPack = new Map((rated?.locations ?? []).map((p) => [p.id, p]));
  const known = [...(logic?.locations ?? []), ...(logic?.out_of_logic ?? [])];
  if (!byPack) {
    const levels = utLevels(logic);
    return known.map((l) => {
      const p = inPack.get(l.id);
      const stand = levelStand(checkLevel(levels.get(l.id), p?.level) ?? Level.None);
      return { ...l, out: stand === "out", glitched: stand === "break", section: p?.section };
    });
  }
  // Universal Tracker, when it runs, still knows each check's region.
  const fromUt = new Map(known.map((l) => [l.id, l]));
  const list: OpenCheck[] = [...inPack.values()].map((p) => {
    const u = fromUt.get(p.id);
    const stand = levelStand(p.level);
    return {
      id: p.id,
      name: p.name,
      region: u?.region || p.group,
      glitched: stand === "break",
      hinted: p.hinted || !!u?.hinted,
      excluded: !!u?.excluded,
      out: stand === "out",
      section: p.section,
    };
  });
  if (unmapped) {
    for (const u of fromUt.values()) if (!inPack.has(u.id)) list.push({ ...u, glitched: false, out: true, unmapped: true });
  }
  return list;
}
