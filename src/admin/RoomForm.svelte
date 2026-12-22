<script lang="ts">
  // Which room to follow: look it up first, then switch.
  import { admin } from "./api.svelte";
  import Act from "./Act.svelte";

  let { ondone }: { ondone?: () => void } = $props();

  const now = admin.state?.target;
  let address = $state(now?.address ?? "");
  let slot = $state(now?.slot ?? "");
  let password = $state("");
  type Found = { asleep: boolean; players: { name: string; game: string }[] };
  let found: Found | null | undefined = $state(undefined);

  const isPage = $derived(/^https?:\/\//i.test(address.trim()));
  const same = $derived(!!now && address.trim() === now.address);
  const form = $derived({ address, slot: isPage ? null : slot, password: password || (same ? null : "") });
  $effect(() => {
    void address;
    found = undefined;
  });
</script>

<div class="form">
  <label class="field">
    Room
    <input bind:value={address} placeholder="https://archipelago.gg/room/…  or  host:port" autocomplete="off" spellcheck="false" />
  </label>
  {#if address.trim() && !isPage}
    <label class="field">
      Any slot name in the room, to log in with first
      <input bind:value={slot} autocomplete="off" />
    </label>
  {/if}
  <label class="field">
    Room password, if it has one
    <input type="password" bind:value={password} autocomplete="off" placeholder={same && now?.has_password ? "unchanged" : ""} />
  </label>
  {#if found}
    <p>
      {found.players.length} players: {found.players.map((p) => `${p.name} (${p.game})`).join(", ")}.
      {#if found.asleep}<span class="dim">The room is asleep. The relay joins when a player opens its page.</span>{/if}
    </p>
  {/if}
  {#if admin.state?.room && !same}
    <p class="dim">The current room is archived, with its history.</p>
  {/if}
  <div class="row">
    {#if isPage && found === undefined}
      <Act primary run={async () => (found = (await admin.act<{ found: Found | null }>("POST", "lookup", form)).found)}>Look up</Act>
    {:else}
      <Act
        primary
        disabled={!address.trim() || (!isPage && !slot.trim())}
        run={async () => {
          await admin.act("PUT", "room", form);
          ondone?.();
        }}>Follow this room</Act
      >
    {/if}
    {#if ondone}<button onclick={ondone}>Cancel</button>{/if}
  </div>
</div>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-width: 34rem;
  }
</style>
