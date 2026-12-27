<script lang="ts">
  // Every option in one place, by what it changes. The menus keep actions.
  import X from "@lucide/svelte/icons/x";
  import type { Settings } from "./backend";
  import { pack } from "./pack/store.svelte";
  import { ut } from "./ut/store.svelte";
  import { palette, PALETTES } from "./palette.svelte";
  import { prefs } from "./prefs.svelte";
  import { updates } from "./updates.svelte";
  import Select from "./ui/Select.svelte";
  import Switch from "./ui/Switch.svelte";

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
    <button class="x" onclick={onclose} aria-label="Close"><X size={18} /></button>
  </div>

  <div class="body">
    <section>
      <h3>Display</h3>
      <div class="group">
        <div class="setting">
          <div class="what">
            <span class="name"
              >Colorblind-friendly colors
              <span class="swatches" aria-hidden="true">
                <span style:background="var(--pin-normal)"></span>
                <span style:background="var(--pin-sequence)"></span>
                <span style:background="var(--pin-none)"></span>
              </span></span
            >
          </div>
          <div class="pick">
            <Select label="Colorblind-friendly colors" value={palette.current} options={[...PALETTES]} onchange={(v) => palette.set(v)} />
          </div>
        </div>
        <Switch label="Streamer mode" checked={settings.streamer_mode} onchange={(on) => onsettings({ ...settings, streamer_mode: on })}>
          Hides the server address.
        </Switch>
      </div>
    </section>

    <section>
      <h3>Map</h3>
      <div class="group">
        <Switch label="Automatically switch map tabs" checked={pack.autoTab} onchange={(on) => pack.setAutoTab(on)} />
        <Switch label="Show remaining number of checks on pins" checked={pack.showCounts} onchange={(on) => pack.setShowCounts(on)} />
      </div>
    </section>

    <section>
      <h3>Hints</h3>
      <div class="group">
        <Switch label="Show a button to ask for hints" checked={prefs.askHints} onchange={(on) => prefs.setAskHints(on)} />
      </div>
    </section>

    <section>
      <h3>Archipelago</h3>
      <div class="group">
        <div class="setting stacked">
          <div class="what">
            <label class="name" for="ap-dir">Archipelago folder</label>
          </div>
          <input
            id="ap-dir"
            placeholder="Find automatically"
            spellcheck="false"
            value={settings.archipelago_dir}
            onchange={async (e) => {
              await onsettings({ ...settings, archipelago_dir: (e.target as HTMLInputElement).value.trim() });
              ut.refresh();
            }}
          />
        </div>
        <div class="setting">
          <div class="what">
            <span class="name">Reload AP world files</span>
          </div>
          <button aria-label="Reload AP world files" disabled={ut.status?.state !== "ready"} onclick={() => ut.restart()}>Reload</button>
        </div>
      </div>
    </section>

    {#if updates.version}
      <section>
        <h3>Updates</h3>
        <div class="group">
          <div class="setting">
            <div class="what">
              <span class="name">Brigantine {updates.version}</span>
              <span class="does" class:failed={!!updates.error} role="status">
                {#if !updates.possible}This copy can't update itself.
                {:else if updates.error}{updates.error}
                {:else if updates.found}Version {updates.found.version} is out. Brigantine will restart to update.
                {:else if updates.checked}You're up to date.
                {:else}Not checked yet.{/if}
              </span>
            </div>
            {#if updates.found}
              <button class="primary" disabled={updates.busy !== null} onclick={() => updates.install()}>{updates.busy === "installing" ? "Updating…" : "Update"}</button>
            {:else if updates.possible}
              <button disabled={updates.busy !== null} onclick={() => updates.check()}>{updates.busy === "checking" ? "Checking…" : "Check now"}</button>
            {/if}
          </div>
          {#if updates.found?.notes}
            <div class="setting">
              <div class="what">
                <span class="name">What's new</span>
                <span class="does notes">{updates.found.notes}</span>
              </div>
            </div>
          {/if}
          {#if updates.possible}
            <Switch label="Check for updates automatically" checked={prefs.checkUpdates} onchange={(on) => prefs.setCheckUpdates(on)}>
              You decide when to install them.
            </Switch>
          {/if}
        </div>
      </section>
    {/if}
  </div>
</dialog>

<style>
  dialog {
    padding: 0;
    width: min(36rem, 92vw);
    max-height: 85vh;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-card);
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
    padding: var(--space-4) var(--space-4) var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-family: var(--font-serif);
    font-size: 1.05rem;
    font-weight: 600;
  }
  .x {
    display: inline-flex;
    padding: var(--space-2);
    background: none;
    color: var(--text-dim);
  }
  .x:not(:disabled):hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .body {
    overflow: auto;
    padding: var(--space-5);
  }
  section + section {
    margin-top: 1.25rem;
  }
  h3 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--text-dim);
  }
  /* Related options share a card, a hairline between them. */
  .group {
    overflow: hidden;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-card);
    background: var(--bg-field);
  }
  .group > :global(* + *) {
    border-top: 1px solid var(--border-strong);
  }
  .group :global(.setting) {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    padding: 0.6rem var(--space-4);
  }
  .group :global(.what) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-0);
  }
  .group :global(.name) {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    font-size: 0.93rem;
    font-weight: 500;
  }
  .group :global(.does) {
    font-size: var(--text-sm);
    line-height: 1.4;
    color: var(--text-dim);
    overflow-wrap: anywhere;
  }
  .group .stacked {
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-3);
  }
  .group .failed {
    color: var(--danger);
  }
  .group .notes {
    white-space: pre-line;
  }
  .setting button {
    flex-shrink: 0;
    padding: 0.3rem var(--space-4);
    font-size: var(--text-md);
  }
  .setting button:not(.primary) {
    background: var(--bg-selected);
    border-color: var(--border-strong);
  }
  .setting button:not(.primary, :disabled):hover {
    background: var(--bg-float-hover);
  }
  /* As wide as its longest choice, so the open list lines up with it. */
  .pick {
    flex: 0 1 13rem;
    min-width: 0;
    font-size: var(--text-md);
  }
  .pick :global(.select) {
    width: 100%;
  }
  .stacked input {
    font-size: var(--text-md);
  }
  .setting button:not(.primary):focus-visible {
    border-color: var(--accent);
  }
  /* The logic colors in use: in logic, sequence break, out of logic. */
  .swatches {
    display: inline-flex;
    gap: 3px;
  }
  .swatches span {
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }
</style>
