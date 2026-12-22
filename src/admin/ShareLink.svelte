<script lang="ts">
  // A room's link for players: shown, copied and replaced.
  import Act from "./Act.svelte";
  import ConfirmDialog from "../lib/ui/ConfirmDialog.svelte";
  import { admin } from "./api.svelte";

  let { id, link, hasLink, onchange }: { id: number; link: string | null; hasLink: boolean; onchange?: () => unknown } = $props();

  let asking = $state(false);
  let error = $state("");

  async function replace() {
    asking = false;
    error = "";
    try {
      await admin.act("POST", `rooms/${id}/link`);
      await onchange?.();
    } catch (e) {
      error = (e as Error).message;
    }
  }
</script>

<div class="row">
  {#if link}
    <input class="grow" readonly value={link} aria-label="Room link" onfocus={(e) => e.currentTarget.select()} />
    <Act primary run={() => navigator.clipboard.writeText(link)} done="Copied.">Copy</Act>
    <button onclick={() => (asking = true)}>Replace</button>
  {:else if hasLink}
    <span class="dim grow">A link is in use, but it was made before this page and can't be shown again.</span>
    <button onclick={() => (asking = true)}>Replace</button>
  {:else}
    <button class="primary" onclick={replace}>Make a link</button>
  {/if}
</div>
{#if error}<p class="bad">{error}</p>{/if}

<ConfirmDialog open={asking} title="Replace the room's link?" confirmLabel="Replace" onconfirm={replace} oncancel={() => (asking = false)}>
  The old link stops working at once, also for players using it now. They will need the new one.
</ConfirmDialog>
