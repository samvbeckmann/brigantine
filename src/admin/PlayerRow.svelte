<script lang="ts">
  // One slot: how it is doing, and who to tag for it.
  import AddPerson from "./AddPerson.svelte";
  import Select from "../lib/ui/Select.svelte";
  import Toggle from "../lib/ui/Toggle.svelte";
  import StateIcon from "../lib/ui/StateIcon.svelte";
  import { admin, ago, type Player } from "./api.svelte";

  /** The choice that opens the form instead. */
  const ADD = "+";

  let { p, now, logicOn }: { p: Player; now: number; logicOn: boolean } = $props();

  let adding = $state(false);
  const people = $derived((admin.state?.people ?? []).toSorted((a, b) => a.name.localeCompare(b.name)));
  const options = $derived([
    { value: "", label: "Nobody" },
    ...people.map((x) => ({ value: x.user_id, label: x.name, title: x.user_id })),
    { value: ADD, label: "Add someone…" },
  ]);

  async function link(user_id: string, tag = p.discord?.tag ?? true) {
    error = "";
    await admin.act("PUT", "players", { name: p.name, user_id, tag });
    adding = false;
  }
  const fail = (e: Error) => (error = e.message);

  let error = $state("");
  const logic = $derived.by(() => {
    const l = p.logic;
    if (p.logic_error && l?.source !== "app") return { bad: true, text: l?.missing === "yaml" ? "Needs this player's YAML (add it under Logic)" : p.logic_error };
    if (l?.in_logic != null) return { bad: false, text: `${l.in_logic} in logic${l.source === "app" ? ", from the player's app" : ""}` };
    return { bad: false, text: logicOn ? "Working out logic…" : "No logic yet" };
  });
</script>

<div class="player-row">
  <div class="what">
    <strong>{p.name}</strong> <span class="dim">{p.game}</span>
    <div class="dim num">
      <span class:good={p.online}>{p.online ? "Logged in" : "Not logged in"}</span> · {p.goal ? "Goal reached · " : ""}{p.checks} / {p.total ?? "?"} checks
      {#if p.last_check}· last check {ago(p.last_check, now)}{/if}
    </div>
    <div class="logic" class:bad={logic.bad} class:dim={!logic.bad}>
      {#if !logic.bad && p.logic?.in_logic != null}<span class="good"><StateIcon kind="in" size={12} /></span>{/if}
      {logic.text}
    </div>
  </div>
  <div class="row who">
    {#if adding}
      <AddPerson onadd={link} oncancel={() => (adding = false)} />
    {:else}
      <span class="dim">Discord</span>
      <Select
        value={p.discord?.user_id ?? ""}
        {options}
        label="Who plays {p.name} on Discord"
        onchange={(v) => {
          if (v === ADD) adding = true;
          else link(v).catch(fail);
        }}
      />
      {#if p.discord}
        <Toggle checked={p.discord.tag} onchange={(on) => link(p.discord!.user_id, on).catch(fail)}>Tag</Toggle>
      {/if}
    {/if}
    {#if error}<span class="bad">{error}</span>{/if}
  </div>
</div>

<style>
  .player-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-5);
    justify-content: space-between;
    align-items: center;
    padding: var(--space-4) 0;
    border-top: 1px solid var(--border);
    font-size: var(--text-md);
    line-height: 1.5;
  }
  .player-row:last-child {
    padding-bottom: 0;
  }
  .what {
    flex: 1 1 16rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
