<script lang="ts">
  // Minimize, maximize and close, at the top right of the window in place of
  // the Windows title bar. Not shown in the browser preview.
  import { onMount } from "svelte";
  import Minus from "@lucide/svelte/icons/minus";
  import Square from "@lucide/svelte/icons/square";
  import Restore from "@lucide/svelte/icons/copy";
  import X from "@lucide/svelte/icons/x";
  import { appWindow } from "../window";

  let maximized = $state(false);

  onMount(() => {
    if (!appWindow) return;
    const w = appWindow;
    const read = () => w.isMaximized().then((m) => (maximized = m), console.error);
    read();
    // Also covers Windows' own ways: Win+Up, or dragging to the top.
    const stop = w.onResized(read);
    return () => void stop.then((f) => f());
  });
</script>

{#if appWindow}
  {@const w = appWindow}
  <!-- Out of the tab order, like a title bar's own buttons. -->
  <div class="window-buttons">
    <button tabindex="-1" title="Minimize" aria-label="Minimize" onclick={() => w.minimize().catch(console.error)}><Minus size={15} aria-hidden="true" /></button>
    <button tabindex="-1" title={maximized ? "Restore" : "Maximize"} aria-label={maximized ? "Restore" : "Maximize"} onclick={() => w.toggleMaximize().catch(console.error)}>
      {#if maximized}<span class="restore"><Restore size={13} aria-hidden="true" /></span>{:else}<Square size={12} aria-hidden="true" />{/if}
    </button>
    <button tabindex="-1" class="close" title="Close" aria-label="Close" onclick={() => w.close().catch(console.error)}><X size={16} aria-hidden="true" /></button>
  </div>
{/if}

<style>
  /* As tall as the bar and flush with the window's corner, so the pointer can
     be thrown there: this undoes the bar's padding (--space-2, --space-3). */
  .window-buttons {
    display: flex;
    flex-shrink: 0;
    align-self: stretch;
    margin: calc(-1 * var(--space-2)) calc(-1 * var(--space-3)) calc(-1 * var(--space-2)) 0;
  }
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 2.8rem;
    padding: 0;
    color: var(--text-dim);
    background: none;
    border: none;
    border-radius: 0;
  }
  button:hover {
    color: var(--text);
    background: var(--bg-hover);
  }
  /* Windows' own red. */
  .close:hover {
    color: #fff;
    background: #c42b1c;
  }
  /* The front pane at the lower left, as Windows draws it. */
  .restore {
    display: inline-flex;
    transform: scaleX(-1);
  }
</style>
