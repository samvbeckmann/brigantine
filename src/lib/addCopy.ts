// Apart from panels.ts, which loads every panel: In Logic opens copies of
// itself, and is also used where the others are not (src/room).

import type { DockviewApi, DockviewPanelApi } from "dockview-core";
import type { PanelDef } from "./panels";

/** Opens another copy of a panel next to an open one: beside it, or below
 *  when that would leave both too narrow to read. */
export function addCopy(api: DockviewApi, def: PanelDef, beside: DockviewPanelApi, params: Record<string, unknown>) {
  let n = 2;
  while (api.getPanel(`${def.id}:${n}`)) n++;
  api.addPanel({
    id: `${def.id}:${n}`,
    component: def.id,
    title: def.title,
    params,
    position: { referencePanel: beside.id, direction: beside.width >= 520 ? "right" : "below" },
  });
}
