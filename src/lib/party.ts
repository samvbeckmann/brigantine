// When a room's last player reaches their goal, the app shows a popup
// with confetti, once per room (ui/Party.svelte).

type Player = { team: number; slot: number };

const GOAL = 30;

/** Whether everyone has reached their goal: "done", or "open" when someone
 *  is known not to have. Null while it can't be told, as just after
 *  connecting. Item link groups count as done; the server says so itself. */
export function roomProgress(
  players: (Player & { status: number | null })[],
  relayed: (Player & { goal: boolean })[],
): "open" | "done" | null {
  if (!players.length) return null;
  const goals = new Map(relayed.map((p) => [`${p.team}:${p.slot}`, p.goal]));
  const standing = players.map((p) => p.status === GOAL || goals.get(`${p.team}:${p.slot}`) || (p.status === null ? null : false));
  if (standing.every((s) => s)) return "done";
  return standing.includes(false) ? "open" : null;
}

const key = (seed: string) => `brigantine.party.${seed}`;

/** Notes that a room was seen with games still going. Only such a room is
 *  celebrated, so opening one that finished long ago is quiet, while one
 *  that finished with the app closed still gets its confetti. */
export function noteOpen(seed: string) {
  if (!localStorage.getItem(key(seed))) localStorage.setItem(key(seed), "open");
}

export const partyDue = (seed: string) => localStorage.getItem(key(seed)) === "open";

export const noteThrown = (seed: string) => localStorage.setItem(key(seed), "done");
