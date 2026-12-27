<script lang="ts">
  // The active room: its state, its players and the link to share.
  import Act from "./Act.svelte";
  import RoomForm from "./RoomForm.svelte";
  import PlayerRow from "./PlayerRow.svelte";
  import ShareLink from "./ShareLink.svelte";
  import ConfirmDialog from "../lib/ui/ConfirmDialog.svelte";
  import { admin, ago, type AdminState } from "./api.svelte";

  let { s }: { s: AdminState } = $props();

  let changing = $state(false);
  let archiving = $state(false);
  let error = $state("");

  const LABEL = {
    idle: "No room",
    paused: "Paused",
    failed: "Stopped",
    connecting: "Connecting",
    following: "In the room",
    sleeping: "Room asleep",
    reconnecting: "Reconnecting",
  };
  const NOTE = {
    idle: "",
    paused: "The relay has left the room. Nothing is recorded until you resume.",
    failed: "",
    connecting: "",
    following: "",
    sleeping: "The relay rejoins when a player opens the room's page.",
    reconnecting: "",
  };
  const online = $derived(s.players.filter((p) => p.online).length);

  async function archive() {
    archiving = false;
    error = "";
    try {
      await admin.act("POST", "room/archive");
    } catch (e) {
      error = (e as Error).message;
    }
  }
</script>

<section class="card">
  <div class="head">
    <h2><span class="dot {s.status.state}"></span>{LABEL[s.status.state]}</h2>
    {#if s.target && !changing}<button onclick={() => (changing = true)}>Change room</button>{/if}
  </div>
  {#if s.status.error || NOTE[s.status.state]}
    <p class:bad={s.status.state === "failed"}>{s.status.error ?? NOTE[s.status.state]}</p>
  {/if}
  {#if changing || !s.target}
    <RoomForm ondone={s.target ? () => (changing = false) : undefined} />
  {:else}
    <p class="address">{s.target.address}</p>
    {#if s.room}
      <p class="dim">
        Seed {s.room.seed} · {online} of {s.players.length} slots logged in · following since {new Date(s.room.created).toLocaleDateString()}
        {#if s.status.state !== "following"}· last in the room {ago(s.room.last_seen, s.now)}{/if}
      </p>
    {/if}
    <div class="row actions">
      {#if s.target.paused}
        <Act primary run={() => admin.act("POST", "room/resume")}>Resume</Act>
      {:else}
        <Act run={() => admin.act("POST", "room/reconnect")}>Reconnect</Act>
        <Act run={() => admin.act("POST", "room/pause")}>Pause</Act>
      {/if}
      <button onclick={() => (archiving = true)}>Archive</button>
    </div>
  {/if}
  {#if error}<p class="bad">{error}</p>{/if}
</section>

{#if s.room}
  <section class="card">
    <h2>Link for players</h2>
    <p class="dim">In Brigantine, players paste it under Room in the top bar. Opened in a browser, on a phone say, it shows the Tracker, the feed and everyone's checks in logic. Anyone with it can see the room.</p>
    <ShareLink id={s.room.id} link={s.room.link} hasLink={s.room.has_link} />
  </section>

  <section class="card">
    <h2>Players</h2>
    <p class="dim">Pick who plays each slot, to tag them in Discord posts. The relay remembers it for the next room.</p>
    {#each s.players as p (`${p.team}:${p.slot}`)}
      <PlayerRow {p} now={s.now} logicOn={!!s.logic} />
    {/each}
  </section>
{/if}

<ConfirmDialog open={archiving} title="Archive this room?" confirmLabel="Archive" onconfirm={archive} oncancel={() => (archiving = false)}>
  The relay leaves the room and records nothing more. Its graph and stats stay under History for good{s.settings.keep_days ? `, and the feed, items and hints for ${s.settings.keep_days} days` : ", as do the feed, items and hints"}.
</ConfirmDialog>

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: start;
    gap: var(--space-3);
  }
  .dot {
    display: inline-block;
    width: 0.6rem;
    height: 0.6rem;
    margin-right: var(--space-3);
    border-radius: 50%;
    background: var(--text-dim);
  }
  .dot.following {
    background: var(--pin-normal);
  }
  .dot.connecting,
  .dot.reconnecting {
    background: var(--pin-sequence);
  }
  .dot.failed {
    background: var(--danger);
  }
  .address {
    overflow-wrap: anywhere;
  }
  .actions {
    margin-top: var(--space-4);
  }
</style>
