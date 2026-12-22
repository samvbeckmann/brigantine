<script lang="ts">
  // Signing in, or choosing the password from a setup link.
  import { admin } from "./api.svelte";

  const token = new URLSearchParams(location.hash.slice(1)).get("setup");
  let password = $state("");
  let again = $state("");
  let error = $state("");
  let busy = $state(false);

  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (token && password !== again) return void (error = "The two passwords differ.");
    busy = true;
    error = "";
    try {
      await admin.enter(token ? "setup" : "login", token ? { token, password } : { password });
      if (token) history.replaceState(null, "", location.pathname);
    } catch (e) {
      error = (e as Error).message;
    }
    busy = false;
  }
</script>

<form class="card" onsubmit={go}>
  <h2>{token ? "Choose the admin password" : "Sign in"}</h2>
  {#if !token && !admin.hasPassword}
    <p>No password has been chosen yet. Open the setup link the relay printed when it started, or make a new one on its machine:</p>
    <p><code>brigantine-relay CONFIG admin</code></p>
  {:else}
    <input type="text" name="username" autocomplete="username" value="admin" hidden />
    <label class="field">
      Password
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" autocomplete={token ? "new-password" : "current-password"} bind:value={password} autofocus required minlength={token ? 10 : undefined} />
    </label>
    {#if token}
      <label class="field">
        Again
        <input type="password" autocomplete="new-password" bind:value={again} required />
      </label>
      <p class="dim">At least 10 characters.</p>
    {/if}
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    <button class="primary" disabled={busy}>{token ? "Set password" : "Sign in"}</button>
  {/if}
</form>

<style>
  form {
    max-width: 22rem;
    margin: 15vh auto 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  h2,
  p {
    margin: 0 !important;
  }
</style>
