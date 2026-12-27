<script lang="ts">
  // The Room menu: where the room's history and everyone's progress come from.
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import RotateCw from "@lucide/svelte/icons/rotate-cw";
  import RoomSource from "./RoomSource.svelte";
  import { webTracker } from "./overview/store.svelte";
  import { openExternal } from "./overview/client";
  import { relay } from "./relay/store.svelte";

  let { streamer }: { streamer: boolean } = $props();

  const relaySays = $derived.by((): { status: string; tone: "good" | "wait" | "bad"; note?: string } => {
    if (relay.error) return { status: "Not connected", tone: "bad", note: relay.error };
    if (relay.state !== "live") return { status: "Connecting…", tone: "wait" };
    const n = relay.players.length;
    switch (relay.status?.state) {
      case "sleeping":
        return { status: "Room asleep", tone: "wait", note: "The relay picks up again when a player wakes the room." };
      case "reconnecting":
        return { status: "Looking for the room", tone: "wait", note: "The relay lost the room and is trying to find it again." };
      case "paused":
        return { status: "Paused", tone: "wait", note: "Nothing new is recorded until it's turned back on." };
      case "archived":
        return { status: "Archived", tone: "wait", note: "You can still see this room's history, but nothing new is recorded." };
      case "failed":
      case "idle":
        return { status: "Can't follow the room", tone: "bad", note: "Whoever runs the relay needs to look at its admin page." };
      default:
        return { status: "Connected", tone: "good", note: `Recording ${n} player${n === 1 ? "" : "s"}` };
    }
  });

  const time = $derived(webTracker.readAt?.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }));

  let copied = $state(false);
  async function copy() {
    await navigator.clipboard.writeText(relay.link);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<div class="menu sheet" role="group" aria-label="Room">
  <RoomSource
    title="Relay"
    id="relay-link"
    help="Adds what happened before you connected, plus everyone's checks and deathlinks. Ask whoever runs it for the link."
    placeholder="https://…/r/1#…"
    value={relay.link}
    hidden={streamer}
    status={relaySays.status}
    tone={relaySays.tone}
    note={relaySays.note}
    onsave={(v) => relay.setLink(v)}
  >
    {#snippet actions()}
      {#if !relay.error}
        <button onclick={() => openExternal(relay.link)} title="The room's page, also good on a phone"><ExternalLink size={14} aria-hidden="true" /> Open</button>
        <button onclick={copy} title="For the other players. Anyone with the link can see the room."
          >{#if copied}<Check size={14} aria-hidden="true" /> Copied{:else}<Copy size={14} aria-hidden="true" /> Copy link{/if}</button
        >
      {/if}
    {/snippet}
  </RoomSource>
  <RoomSource
    title="Web tracker"
    id="web-tracker"
    help={relay.covers ? "Adds every player's hints. The relay covers the rest." : "Adds every player's hints, checks and last activity, for rooms on archipelago.gg or another web host."}
    placeholder="https://archipelago.gg/room/…"
    value={webTracker.url}
    hidden={streamer}
    status={webTracker.error ? "Not working" : webTracker.data ? "Connected" : "Connecting…"}
    tone={webTracker.error ? "bad" : webTracker.data ? "good" : "wait"}
    note={webTracker.error ?? (time ? `Updated ${time}` : null)}
    onsave={(v) => webTracker.setUrl(v)}
  >
    {#snippet actions()}
      {#if webTracker.data}
        <button onclick={() => openExternal(webTracker.data!.tracker_url)}><ExternalLink size={14} aria-hidden="true" /> Open</button>
      {/if}
      <button onclick={() => webTracker.refresh()} disabled={webTracker.loading} title="It also updates by itself every minute"><RotateCw size={14} aria-hidden="true" /> Refresh</button>
    {/snippet}
  </RoomSource>
</div>

<style>
  .menu {
    right: 0;
    width: min(22rem, calc(100vw - 16px));
  }
</style>
