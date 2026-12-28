<script lang="ts">
  // Archived rooms, and what the relay has been doing.
  import { onMount } from "svelte";
  import ShareLink from "./ShareLink.svelte";
  import ConfirmDialog from "../lib/ui/ConfirmDialog.svelte";
  import { partsText, type Part } from "../lib/ap/types";
  import { admin, type AdminState, type ArchivedRoom } from "./api.svelte";

  let { s }: { s: AdminState } = $props();

  interface RoomEvent {
    id: number;
    time: number;
    kind: string;
    team?: number;
    slot?: number;
    data: any;
  }
  let rooms: ArchivedRoom[] = $state([]);
  let events: RoomEvent[] = $state.raw([]);
  let log: { time: number; level: string; text: string }[] = $state.raw([]);
  let deleting: ArchivedRoom | null = $state(null);
  let error = $state("");

  const fail = (e: Error) => (error = e.message);
  const load = () => admin.get<{ rooms: ArchivedRoom[] }>("rooms").then((r) => (rooms = r.rooms), fail);
  const follow = () =>
    admin.get<{ events: RoomEvent[]; log: typeof log }>("activity").then((r) => {
      events = r.events;
      log = r.log.toReversed();
    }, fail);
  onMount(() => {
    load();
    follow();
    const t = setInterval(follow, 5000);
    return () => clearInterval(t);
  });

  async function remove(id: number) {
    deleting = null;
    await admin.act("DELETE", `rooms/${id}`).catch(fail);
    await load();
  }

  const who = (e: RoomEvent) => s.players.find((p) => p.team === e.team && p.slot === e.slot)?.name ?? "";
  function say(e: RoomEvent): string {
    const n = e.data.list?.length ?? 0;
    switch (e.kind) {
      case "message":
        return partsText(e.data.parts as Part[]);
      case "check":
        return `${who(e)} checked ${n === 1 ? (e.data.list[0].name ?? "a location") : `${n} locations`}`;
      case "item":
        return `${who(e)} received ${n === 1 ? "an item" : `${n} items`}`;
      case "hint":
        return n === 1 ? `Hint for ${e.data.list[0].to_name}: ${e.data.list[0].item}${e.data.list[0].found ? " (found)" : ""}` : `${n} hints`;
      case "logic":
        return e.data.in_logic == null ? `No logic for ${who(e)}` : `${who(e)} has ${e.data.in_logic} in logic`;
      case "announce":
        return `Announced ${e.data.new} new for ${who(e)}`;
      case "go":
        return `Announced go mode for ${who(e)}`;
      case "deathlink":
        return `Deathlink from ${who(e) || e.data.source || "someone"}`;
      case "goal":
        return `${who(e)} reached their goal`;
      case "color":
        return `${who(e)} picked a color`;
      case "gap":
        return `The relay was away for ${Math.max(1, Math.round((e.data.end - e.data.start) / 60_000))} min`;
      default:
        return e.kind;
    }
  }
  const time = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
  const day = (t: number) => new Date(t).toLocaleDateString();
  const sum = (r: ArchivedRoom, k: "checks" | "total" | "deaths") => r.players.reduce((n, p) => n + (p[k] ?? 0), 0);
</script>

{#if error}<p class="bad">{error}</p>{/if}
<section class="card">
  <h2>Archived rooms</h2>
  {#each rooms as r (r.id)}
    <div class="room">
      <div class="head">
        <div>
          <strong>{r.players.map((p) => p.name).join(", ") || r.source}</strong>
          <div class="dim num">
            {day(r.created)} to {day(r.archived)} · {sum(r, "checks")} / {sum(r, "total")} checks · {r.players.filter((p) => p.goal).length} of {r.players.length} goals ·
            {sum(r, "deaths")} deathlinks{r.trimmed ? " · graph and stats only" : ""}
          </div>
        </div>
        <button class="danger" onclick={() => (deleting = r)}>Delete</button>
      </div>
      <ShareLink id={r.id} link={r.link} hasLink={r.has_link} onchange={load} />
    </div>
  {:else}
    <p class="dim">None yet. A room moves here when you archive it or switch to another.</p>
  {/each}
</section>

<section class="card">
  <h2>Activity in the room</h2>
  <ol class="lines">
    {#each events as e (e.id)}
      <li><time class="num">{time.format(e.time)}</time> {say(e)}</li>
    {:else}
      <li class="dim">Nothing yet.</li>
    {/each}
  </ol>
</section>

<section class="card">
  <h2>Relay log</h2>
  <ol class="lines">
    {#each log as l, i (i)}
      <li class:bad={l.level === "ERROR"} class:warn={l.level === "WARN"}><time class="num">{time.format(l.time)}</time> {l.text}</li>
    {/each}
  </ol>
</section>

<ConfirmDialog open={!!deleting} title="Delete this room?" confirmLabel="Delete" onconfirm={() => remove(deleting!.id)} oncancel={() => (deleting = null)}>
  Its whole history goes with it: feed, graph and stats. Links to it stop working. This can't be undone.
</ConfirmDialog>

<style>
  .room {
    padding: var(--space-4) 0;
    border-top: 1px solid var(--border);
    font-size: var(--text-md);
    line-height: 1.5;
  }
  .room:last-child {
    padding-bottom: 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: start;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }
  .lines {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 22rem;
    overflow: auto;
    font-size: var(--text-md);
    line-height: 1.6;
    overflow-wrap: anywhere;
  }
  time {
    color: var(--text-faint);
    margin-right: var(--space-2);
  }
  .warn {
    color: var(--pin-sequence);
  }
</style>
