<script lang="ts">
  import Act from "./Act.svelte";
  import AddPerson from "./AddPerson.svelte";
  import ConfirmDialog from "../lib/ui/ConfirmDialog.svelte";
  import Toggle from "../lib/ui/Toggle.svelte";
  import { admin, type AdminState, type Person } from "./api.svelte";

  let { s }: { s: AdminState } = $props();
  let webhook = $state("");
  let error = $state("");
  let removing: Person | null = $state(null);
  const slots = (id: string) => s.players.filter((p) => p.discord?.user_id === id).map((p) => p.name);
  const set = (body: object) =>
    admin.act("PUT", "settings", body).then(
      () => (error = ""),
      (e) => (error = e.message),
    );
</script>

<section class="card">
  <h2>Discord channel</h2>
  {#if s.settings.webhook}
    <p>Posting through the webhook ending in <code>{s.settings.webhook}</code>.</p>
    <div class="row">
      <Act run={() => admin.act("POST", "discord/test")} done="Sent. Check the channel.">Send a test message</Act>
      <Act danger run={() => admin.act("PUT", "settings", { webhook: "" })}>Remove</Act>
    </div>
  {:else}
    <p class="dim">In Discord, open the channel's settings, then Integrations ▸ Webhooks, and copy a webhook's URL.</p>
  {/if}
  <div class="row new">
    <input class="grow" type="password" autocomplete="off" bind:value={webhook} aria-label="Webhook URL" placeholder={s.settings.webhook ? "Paste another webhook to change it" : "https://discord.com/api/webhooks/…"} />
    <Act
      primary
      disabled={!webhook.trim()}
      run={async () => {
        await admin.act("PUT", "settings", { webhook });
        webhook = "";
      }}
      done="Saved.">Save</Act
    >
  </div>
</section>

<section class="card">
  <h2>What to announce</h2>
  <Toggle checked={s.settings.post_logic} onchange={(on) => set({ post_logic: on })}>New checks in logic and go mode, in Discord</Toggle>
  <Toggle checked={s.settings.post_goals} onchange={(on) => set({ post_goals: on })}>Reached goals, in Discord</Toggle>
  <Toggle checked={s.settings.chat} onchange={(on) => set({ chat: on })}>New checks in logic and go mode, in the game's chat as the player</Toggle>
  {#if error}<p class="bad">{error}</p>{/if}
</section>

<section class="card">
  <h2>People</h2>
  <p class="dim">
    Everyone you play with, kept between rooms. Pick who plays which slot under Room. To get a user ID, turn on Developer Mode in Discord's settings, then right-click
    the person and choose Copy User ID. Adding the same ID again renames them.
  </p>
  {#if s.people.length}
    <table class="list">
      <tbody>
        {#each s.people.toSorted((a, b) => a.name.localeCompare(b.name)) as p (p.user_id)}
          <tr>
            <td>{p.name}</td>
            <td class="dim num">{p.user_id}</td>
            <td class="dim">{slots(p.user_id).join(", ")}</td>
            <td class="end"><button class="danger" aria-label="Remove {p.name}" onclick={() => (removing = p)}>Remove</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <div class="new"><AddPerson /></div>
</section>

<ConfirmDialog
  open={!!removing}
  title="Remove {removing?.name}?"
  confirmLabel="Remove"
  onconfirm={() => {
    const id = removing!.user_id;
    removing = null;
    admin.act("DELETE", `people/${id}`).then(
      () => (error = ""),
      (e) => (error = e.message),
    );
  }}
  oncancel={() => (removing = null)}
>
  They are no longer tagged, and their slots go back to Nobody.
</ConfirmDialog>

<style>
  .new {
    margin-top: var(--space-4);
  }
</style>
