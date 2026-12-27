<script lang="ts">
  import Act from "./Act.svelte";
  import { admin, type AdminState } from "./api.svelte";

  let { s }: { s: AdminState } = $props();
  let days: number | null = $state(null);
  let current = $state("");
  let next = $state("");
  let again = $state("");

  async function change() {
    if (next !== again) throw new Error("The two new passwords differ.");
    await admin.act("PUT", "password", { current, new: next });
    current = next = again = "";
  }
</script>

<section class="card">
  <h2>Archived rooms</h2>
  <div class="row">
    <label class="keep">Keep all details for <input type="number" min="0" max="3650" value={days ?? s.settings.keep_days} oninput={(e) => (days = e.currentTarget.valueAsNumber)} /> days</label>
    <Act
      primary
      disabled={days === null || !Number.isInteger(days) || days < 0 || days === s.settings.keep_days}
      run={async () => {
        await admin.act("PUT", "settings", { keep_days: days });
        days = null;
      }}
      done="Saved.">Save</Act
    >
  </div>
  <p class="dim">After that, the feed, items and hints are deleted. The graph and stats are kept for good, until you delete the room under History. 0 keeps everything.</p>
</section>

<section class="card">
  <h2>Admin password</h2>
  {#if s.env_password}
    <p class="dim">It is set in the relay's environment (BRIGANTINE_ADMIN_PASSWORD). Change it there.</p>
  {:else}
    <form class="pw" onsubmit={(e) => e.preventDefault()}>
      <input type="text" name="username" autocomplete="username" value="admin" hidden />
      <label class="field">Current password <input type="password" autocomplete="current-password" bind:value={current} /></label>
      <label class="field">New password <input type="password" autocomplete="new-password" bind:value={next} /></label>
      <label class="field">New password again <input type="password" autocomplete="new-password" bind:value={again} /></label>
      <div class="row"><Act primary disabled={!current || !next || !again} run={change} done="Changed. Other browsers are signed out.">Change password</Act></div>
    </form>
  {/if}
</section>

<p class="dim version">Brigantine Relay {s.version}</p>

<style>
  .keep input {
    width: 5rem;
    margin: 0 var(--space-2);
  }
  .keep {
    font-size: var(--text-md);
  }
  .pw {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    max-width: 22rem;
  }
  .version {
    text-align: center;
    font-size: var(--text-sm);
  }
</style>
