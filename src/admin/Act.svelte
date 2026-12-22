<script lang="ts">
  // A button that does something on the relay: busy while it runs, then
  // says what went wrong, or that it worked.
  import type { Snippet } from "svelte";

  let {
    run,
    done = "",
    primary = false,
    danger = false,
    disabled = false,
    children,
  }: { run: () => Promise<unknown>; done?: string; primary?: boolean; danger?: boolean; disabled?: boolean; children: Snippet } = $props();

  let busy = $state(false);
  let error = $state("");
  let ok = $state(false);

  async function go() {
    busy = true;
    error = "";
    ok = false;
    try {
      await run();
      if (done) {
        ok = true;
        setTimeout(() => (ok = false), 4000);
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    busy = false;
  }
</script>

<button class:primary class:danger disabled={disabled || busy} onclick={go}>{@render children()}</button>
<span class="said" role="status">
  {#if error}<span class="bad">{error}</span>{:else if ok}<span class="good">{done}</span>{/if}
</span>

<style>
  .said {
    font-size: var(--text-md);
  }
  .said:empty {
    display: none;
  }
</style>
