<script lang="ts">
  // Every option in one place, by what it changes. The menus keep actions.
  import X from "@lucide/svelte/icons/x";
  import type { Settings } from "./backend";
  import { pack } from "./pack/store.svelte";
  import { ut } from "./ut/store.svelte";
  import { palette } from "./palette.svelte";
  import { relay } from "./relay/store.svelte";
  import { ap } from "./ap/store.svelte";
  import { prefs } from "./prefs.svelte";
  import Toggle from "./ui/Toggle.svelte";

  let {
    open,
    onclose,
    settings,
    onsettings,
  }: {
    open: boolean;
    onclose: () => void;
    settings: Settings;
    onsettings: (s: Settings) => void | Promise<void>;
  } = $props();

  const relayNote = $derived.by(() => {
    if (!ap.room) return "Connect a slot first: each room has its own link.";
    if (relay.error) return relay.error;
    if (relay.state === "connecting") return "Connecting…";
    if (relay.state === "live") {
      const s = relay.status;
      if (s?.state === "sleeping") return "Connected. The room is asleep; the relay rejoins when a player wakes it.";
      if (s?.state === "reconnecting") return "Connected, but the relay has lost the room and is looking for it.";
      if (s?.state === "paused") return "Connected. The relay is paused, so nothing new is recorded.";
      if (s?.state === "failed" || s?.state === "idle") return "Connected, but the relay can't follow the room. Whoever runs it needs to look at its admin page.";
      if (s?.state === "archived") return "Connected. This room is archived, so nothing new is recorded.";
      return `Connected. Recording ${relay.players.length} players.`;
    }
    return "Optional. An always-on Brigantine Relay fills in the feed from before you connected, and everyone's checks and deathlinks. Paste the room's link.";
  });

  let dialog: HTMLDialogElement | undefined = $state();
  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="options-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onclick={(e) => {
    if (e.target === dialog) onclose();
  }}
  onkeydown={(e) => {
    if (e.key === "Escape") e.stopPropagation();
  }}
>
  <div class="head">
    <h2 id="options-title">Options</h2>
    <button class="x" onclick={onclose} aria-label="Close"><X size={16} /></button>
  </div>

  <div class="body">
    <section>
      <h3>Display</h3>
      <div class="opt">
        <Toggle checked={palette.colorblind} onchange={(on) => palette.set(on)}>Colorblind-friendly colors</Toggle>
        <p>Logic colors that stay distinct with red-green colorblindness: teal for in logic, orange for out of logic.</p>
      </div>
      <div class="opt">
        <Toggle checked={pack.splitPins} onchange={(on) => pack.setSplitPins(on)}>Split pin colors</Toggle>
        <p>Draw pins with mixed checks as colored triangles, like PopTracker. Off: one blended color.</p>
      </div>
      <div class="opt">
        <Toggle checked={pack.showCounts} onchange={(on) => pack.setShowCounts(on)}>Check counts on pins</Toggle>
        <p>Show how many checks are left on each map pin.</p>
      </div>
    </section>

    <section>
      <h3>Tracking</h3>
      <div class="opt">
        <Toggle checked={pack.autoTab} onchange={(on) => pack.setAutoTab(on)}>Follow the game</Toggle>
        <p>Let the pack's scripts switch map tabs as you move around in the game.</p>
      </div>
      <div class="opt">
        <Toggle checked={prefs.askHints} onchange={(on) => prefs.setAskHints(on)}>Hint request buttons</Toggle>
        <p>Offer "Ask for a hint" when a check is expanded, in the In Logic list and map popups.</p>
      </div>
      <div class="opt">
        <Toggle checked={prefs.announceLogic} onchange={(on) => prefs.setAnnounceLogic(on)}>Announce new checks in chat</Toggle>
        <p>After a pickup puts checks in logic, say how many in the room's chat, so everyone sees it.{relay.announces ? " Off for now: this room's relay makes the announcements." : ""}</p>
      </div>
    </section>

    <section>
      <h3>Relay</h3>
      <div class="opt">
        <label class="field" for="relay-link">Room link</label>
        <!-- The link holds the room's key, so it is hidden while streaming. -->
        <input
          id="relay-link"
          type={settings.streamer_mode ? "password" : "text"}
          autocomplete="off"
          spellcheck="false"
          placeholder="https://…/r/1#…"
          disabled={!ap.room}
          value={relay.link}
          onchange={(e) => relay.setLink((e.target as HTMLInputElement).value)}
        />
        <p class:bad={!!relay.error}>{relayNote}</p>
      </div>
    </section>

    <section>
      <h3>Archipelago</h3>
      <div class="opt">
        <Toggle checked={settings.streamer_mode} onchange={(on) => onsettings({ ...settings, streamer_mode: on })}>Streamer mode</Toggle>
        <p>Hide the server address while streaming.</p>
      </div>
      <div class="opt">
        <label class="field" for="ap-dir">Archipelago folder</label>
        <input
          id="ap-dir"
          placeholder="Find automatically"
          value={settings.archipelago_dir}
          onchange={async (e) => {
            await onsettings({ ...settings, archipelago_dir: (e.target as HTMLInputElement).value.trim() });
            ut.refresh();
          }}
        />
        <p>Where Archipelago is installed, for Universal Tracker. Leave blank to look in the usual places.</p>
        <button
          class="reload"
          disabled={ut.status?.state !== "ready"}
          onclick={() => ut.restart()}
        >Reload Archipelago worlds</button>
        <p>Restart Universal Tracker so it loads the worlds in custom_worlds again, after you rebuild an apworld.</p>
      </div>
    </section>
  </div>
</dialog>

<style>
  dialog {
    padding: 0;
    width: min(32rem, 92vw);
    max-height: 85vh;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-panel);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.5);
    /* Opens by rising and fading in over the darkening scrim, and closes
       the same way in reverse. display and overlay are animated as
       discrete steps so the dialog stays shown until it has faded out. */
    opacity: 0;
    transform: translateY(0.5rem) scale(0.97);
    transition:
      opacity var(--motion) var(--ease-out),
      transform var(--motion) var(--ease-out),
      overlay var(--motion) allow-discrete,
      display var(--motion) allow-discrete;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
    opacity: 1;
    transform: none;
  }
  @starting-style {
    dialog[open] {
      opacity: 0;
      transform: translateY(0.5rem) scale(0.97);
    }
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0);
    transition:
      background var(--motion) var(--ease-out),
      overlay var(--motion) allow-discrete,
      display var(--motion) allow-discrete;
  }
  dialog[open]::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  @starting-style {
    dialog[open]::backdrop {
      background: rgb(0 0 0 / 0);
    }
  }
  .head {
    display: flex;
    align-items: center;
    padding: var(--space-3) var(--space-4) var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }
  .x {
    display: inline-flex;
    padding: var(--space-1);
    background: none;
    border: none;
    color: var(--text-dim);
  }
  .x:hover {
    color: var(--text);
  }
  .body {
    overflow: auto;
    padding: var(--space-2) var(--space-5) var(--space-5);
  }
  section + section {
    border-top: 1px solid var(--border);
  }
  h3 {
    margin: var(--space-4) 0 var(--space-2);
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--accent);
  }
  .opt {
    margin-bottom: var(--space-4);
  }
  /* Toggles flush with the headings; what an option does sits under its
     label's text, past the checkbox. */
  .opt :global(.toggle) {
    padding: 0;
  }
  .opt p {
    margin: var(--space-1) 0 0 calc(13px + var(--space-2));
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .opt p.bad {
    color: var(--danger);
  }
  .opt .field {
    display: block;
    padding: 0;
    margin-bottom: var(--space-1);
  }
  .opt input,
  .opt .reload,
  .opt .field + input + p,
  .opt .reload + p {
    margin-left: 0;
  }
  .opt input {
    width: 100%;
    box-sizing: border-box;
  }
  .reload {
    margin-top: var(--space-3);
  }
</style>
