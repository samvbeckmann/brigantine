<script lang="ts">
  // Universal Tracker's state and the files it reads.
  import Act from "./Act.svelte";
  import Files from "./Files.svelte";
  import { admin, type AdminState } from "./api.svelte";

  let { s }: { s: AdminState } = $props();
  const LABEL = { stopped: "Not running", starting: "Starting…", ready: "Running", failed: "Stopped after a problem" };
</script>

<section class="card">
  <h2>Universal Tracker</h2>
  {#if !s.logic}
    <p>Logic is turned off in the relay's config. Players' own Brigantine apps fill it in while they are open.</p>
  {:else if !s.logic.ap_dir}
    <p class="bad">No Archipelago install was found on the relay's machine.</p>
    <p class="dim">Set <code>archipelago_dir</code> in its config. Until then, logic comes from players' apps.</p>
  {:else}
    <p>
      <span class:good={s.logic.state === "ready"} class:bad={s.logic.state === "failed"}>{LABEL[s.logic.state]}</span>
      {#if s.logic.ap_version}<span class="dim">· Archipelago {s.logic.ap_version} · Universal Tracker {s.logic.ut_version}</span>{/if}
    </p>
    {#if !s.logic.ut_installed}<p class="bad">Universal Tracker is missing. Upload tracker.apworld below.</p>{/if}
    {#if s.logic.error}<p class="bad">{s.logic.error}</p>{/if}
    <Act run={() => admin.act("POST", "logic/restart")} done="Restarting.">Restart logic</Act>
  {/if}
</section>

{#if s.logic?.ap_dir}
  <Files kind="yamls" title="Player YAMLs" accept=".yaml,.yml" note="Some games can only be worked out with the player's YAML. Keep just this room's here: every file in the folder is read." />
  <Files kind="apworlds" title="Apworlds" accept=".apworld" note="A game that doesn't come with Archipelago needs its apworld. These run as programs on the relay's machine, so upload only ones you trust." />
{/if}
