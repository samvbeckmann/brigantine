<script lang="ts">
  // A popup, with confetti in the players' colors until it is closed, once
  // everyone in the room has reached their goal.
  import { untrack } from "svelte";
  import { ap } from "../ap/store.svelte";
  import type { PlayerView } from "../ap/types";
  import { noteOpen, noteThrown, partyDue, roomProgress } from "../party";
  import { colors } from "../relay/colors.svelte";
  import { relay } from "../relay/store.svelte";
  import Confetti from "./Confetti.svelte";
  import GoIcon from "./GoIcon.svelte";

  /** The finished room, kept as it was: the popup outlives a disconnect. */
  let party = $state<{ seed: string; players: PlayerView[] } | null>(null);
  let dialog: HTMLDialogElement | undefined = $state();

  const progress = $derived(ap.room ? roomProgress(ap.room.players, relay.seed === ap.room.seed ? relay.players : []) : null);

  $effect(() => {
    const room = ap.room;
    if (!room) return;
    if (progress === "open") noteOpen(room.seed);
    else if (progress === "done" && partyDue(room.seed)) untrack(() => (party ??= { seed: room.seed, players: room.players }));
  });

  // After the confetti's own effect, which comes first as a child, so the
  // popup is in front of it.
  $effect(() => {
    if (party && !dialog?.open) dialog?.showModal();
  });

  // The players' colors, with the app's teal and white. Looked up as it
  // falls: on opening, the relay may only now be telling what they picked.
  const palette = $derived([...new Set([...(party?.players ?? ap.room?.players ?? []).map((p) => colors.of(p.team, p.slot)), "#4fb3c8", "#f4f4f5"])]);

  function closed() {
    if (party) noteThrown(party.seed);
    party = null;
  }
</script>

<Confetti on={!!party} {palette} />

<!-- It can open while someone is typing or clicking, so it takes neither
     Enter nor a click beside it as an answer: only its button and Escape. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  aria-labelledby="party-title"
  onclose={closed}
  onkeydown={(e) => {
    // Escape closes this, not whatever is under it (a map popup).
    if (e.key === "Escape") e.stopPropagation();
  }}
>
  {#if party}
    <div class="body">
      <span class="icon"><GoIcon size={36} /></span>
      <!-- svelte-ignore a11y_autofocus -->
      <h2 id="party-title" tabindex="-1" autofocus>Everyone reached their goal!</h2>
      <ul>
        {#each party.players as p (`${p.team}:${p.slot}`)}
          <li style:--c={colors.of(p.team, p.slot)}>
            <span class="name">{p.name}</span>
            <span class="game">{p.game}</span>
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={() => dialog?.close()}>Close</button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-card);
    background: var(--bg-float);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.5);
    width: min(26rem, 90vw);
  }
  /* The confetti's canvas dims the window instead. */
  dialog::backdrop {
    background: none;
  }
  .body {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-6) var(--space-5) var(--space-5);
  }
  .icon {
    display: flex;
    color: var(--pin-normal);
  }
  h2 {
    margin: 0;
    font-family: var(--font-serif);
    font-size: 1.3rem;
    font-weight: 400;
    text-align: center;
    outline: none;
  }
  ul {
    align-self: stretch;
    max-height: 45vh;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  li {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    margin-bottom: var(--space-1);
    border-right: 2px solid var(--c);
    background: color-mix(in srgb, var(--c) 22%, var(--bg-float));
  }
  .name {
    flex: none;
    font-weight: 600;
  }
  .game {
    min-width: 0;
    overflow: hidden;
    color: var(--text-dim);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
