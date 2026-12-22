<script lang="ts">
  // Saves someone on Discord, to pick for any slot in any room.
  import Act from "./Act.svelte";
  import { admin } from "./api.svelte";

  let { onadd, oncancel }: { onadd?: (id: string) => Promise<unknown> | void; oncancel?: () => void } = $props();
  let name = $state("");
  let id = $state("");
</script>

<form class="row" onsubmit={(e) => e.preventDefault()}>
  <input placeholder="Name" aria-label="Name" bind:value={name} autocomplete="off" />
  <input class="id" placeholder="Discord user ID" aria-label="Discord user ID" inputmode="numeric" bind:value={id} autocomplete="off" />
  <Act
    primary
    disabled={!name.trim() || !id.trim()}
    run={async () => {
      const saved = id.trim();
      await admin.act("PUT", "people", { user_id: saved, name });
      await onadd?.(saved);
      name = id = "";
    }}>Add</Act
  >
  {#if oncancel}<button type="button" onclick={oncancel}>Cancel</button>{/if}
</form>

<style>
  input {
    width: 10rem;
  }
  .id {
    width: 12rem;
  }
</style>
