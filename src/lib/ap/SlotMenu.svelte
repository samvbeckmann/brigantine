<script lang="ts">
  // What a slot's name in the top bar opens: how it is doing, the user's
  // choices for it, and leaving. `onact` closes the menu, choices don't.
  import MapIcon from "@lucide/svelte/icons/map";
  import RotateCw from "@lucide/svelte/icons/rotate-cw";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Unplug from "@lucide/svelte/icons/unplug";
  import { ap } from "./store.svelte";
  import { pack } from "../pack/store.svelte";
  import { canShow, packFor } from "../showGame";
  import type { Settings } from "../backend";
  import { colors } from "../relay/colors.svelte";
  import ColorPicker from "../ui/ColorPicker.svelte";
  import Switch from "../ui/Switch.svelte";
  import type { SlotView } from "./types";

  let {
    slot,
    settings,
    onme,
    onact,
  }: {
    slot: SlotView;
    settings: Settings;
    onme: (me: boolean) => void;
    onact: (what: "show" | "disconnect" | "reconnect" | "remove") => void;
  } = $props();

  const phase = $derived(slot.status.state);
  const status = $derived(
    { connected: "Connected", connecting: "Connecting…", authenticating: "Logging in…", reconnecting: "Reconnecting…", disconnected: "Disconnected" }[phase],
  );
  const problem = $derived("error" in slot.status ? slot.status.error : null);
  const done = $derived(slot.total ? Math.floor((slot.checked / slot.total) * 100) : 0);
  const cost = $derived(ap.hintCost(slot));
  const hints = $derived.by(() => {
    if (!ap.room) return null;
    if (!cost) return "Hints are free";
    const n = Math.floor(slot.hint_points / cost);
    return n ? `Enough for ${n} hint${n === 1 ? "" : "s"}` : `${cost - slot.hint_points} more for a hint`;
  });

  // The packs there are, to know which one is for this game.
  if (!pack.library) void pack.refreshLibrary();

  // Kept inside the window when the name is near its right edge.
  function fit(el: HTMLElement) {
    const over = el.getBoundingClientRect().right - (document.documentElement.clientWidth - 8);
    if (over > 0) el.style.left = `${-over}px`;
  }
</script>

<div class="menu sheet slot-menu" role="group" aria-label={slot.name} use:fit>
  <div class="head">
    <div class="sheet-title">
      <span class="sheet-name" class:me={slot.me}>{slot.name}</span>
      <span class="sheet-status {phase === "connected" ? "good" : phase === "disconnected" ? "bad" : "wait"}" role="status">{status}</span>
    </div>
    {#if slot.game}<div class="dim">{slot.game}</div>{/if}
    {#if problem}
      <p class="problem">{problem}{#if slot.status.state === "reconnecting"}<br />Trying again in {slot.status.in_secs}s.{/if}</p>
    {/if}
    {#if canShow(settings, slot)}
      <button class="show" onclick={() => onact("show")} title={packFor(settings, slot) ? "Switches the map and In Logic to this slot" : "Switches In Logic to this slot. You have no map for this game."}
        ><MapIcon size={14} aria-hidden="true" /> Show this game</button
      >
    {/if}
  </div>

  {#if slot.slot !== null}
    <dl>
      <dt>Checks</dt>
      <dd class="num">{slot.checked} / {slot.total}<span class="dim more">{done}%</span></dd>
      <dt>Hint points</dt>
      <dd><span class="num">{slot.hint_points}</span>{#if hints}<span class="dim more">{hints}</span>{/if}</dd>
    </dl>
  {/if}

  <div class="choices">
    <Switch label="I'm playing this slot" checked={slot.me} onchange={onme} />
    {#if slot.me && colors.ready && slot.team !== null && slot.slot !== null}
      {@const [team, number] = [slot.team, slot.slot]}
      <ColorPicker
        color={colors.of(team, number)}
        taken={colors.takenBy(team, number)}
        onpick={(c) => colors.pick(team, number, c)}
      />
    {/if}
  </div>

  <div class="sheet-actions">
    {#if phase !== "connected"}
      <button class="primary" onclick={() => onact("reconnect")}><RotateCw size={14} aria-hidden="true" /> {phase === "disconnected" ? "Reconnect" : "Try now"}</button>
    {/if}
    {#if phase !== "disconnected"}
      <button onclick={() => onact("disconnect")} title="Stays in the top bar, ready to reconnect"><Unplug size={14} aria-hidden="true" /> Disconnect</button>
    {/if}
    <button class="remove" onclick={() => onact("remove")} title="Disconnects and takes it out of the top bar"><Trash size={14} aria-hidden="true" /> Remove</button>
  </div>
</div>

<style>
  .slot-menu {
    left: 0;
    width: min(19rem, calc(100vw - 16px));
  }
  .sheet-name.me {
    color: var(--you);
  }
  .slot-menu .head .problem {
    margin-top: var(--space-2);
    color: var(--danger);
  }
  .show {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    width: 100%;
    margin-top: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: var(--bg-input);
  }
  .show:not(:disabled):hover {
    background: var(--bg-input-hover);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--space-1) var(--space-3);
    margin: 0;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
    text-align: right;
  }
  .more {
    margin-left: var(--space-3);
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  /* The settings row, without the settings window's own padding. */
  .choices :global(.setting) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 0;
    background: none;
  }
  .choices :global(.setting .what) {
    display: flex;
    flex-direction: column;
  }
</style>
