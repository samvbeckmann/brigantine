<script lang="ts">
  // One address the room's information comes from: how it is doing, and the
  // address itself only while it is being set, as it says nothing to read.
  import type { Snippet } from "svelte";
  import Pencil from "@lucide/svelte/icons/pencil";

  let {
    title,
    id,
    help,
    placeholder,
    value,
    hidden,
    status,
    tone,
    note = null,
    onsave,
    actions,
  }: {
    title: string;
    /** The address field's. */
    id: string;
    /** What it is for, shown while there is none. */
    help: string;
    placeholder: string;
    value: string;
    /** Dots instead of the address (streamer mode). */
    hidden: boolean;
    status: string;
    tone: "good" | "wait" | "bad";
    note?: string | null;
    /** The new address; empty takes it away. */
    onsave: (value: string) => void;
    /** Buttons for when it is set. */
    actions: Snippet;
  } = $props();

  let editing = $state(false);
  let draft = $state("");
  const field = $derived(editing || !value);

  function edit() {
    draft = value;
    editing = true;
  }
  function save(v: string) {
    onsave(v.trim());
    editing = false;
    draft = "";
  }
  /** Ready to type over when it was asked for, not when the menu opens. */
  function focus(el: HTMLInputElement) {
    if (editing) el.select();
  }
</script>

<section>
  <div class="sheet-title">
    <span class="sheet-name">{title}</span>
    {#if value}<span class="sheet-status {tone}" role="status">{status}</span>{/if}
  </div>
  {#if !value}
    <p class="dim">{help}</p>
  {:else if note}
    <p class={tone === "bad" ? "bad-text" : "dim"}>{note}</p>
  {/if}
  {#if field}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        if (draft.trim()) save(draft);
      }}
    >
      <!-- A relay's link holds the room's key, so it is hidden while streaming. -->
      <input {id} type={hidden ? "password" : "text"} autocomplete="off" spellcheck="false" {placeholder} aria-label="{title} address" bind:value={draft} use:focus />
      <button type="submit" class="primary" disabled={!draft.trim()}>{editing ? "Save" : "Connect"}</button>
    </form>
  {/if}
</section>
{#if value}
  <div class="sheet-actions joined">
    {#if editing}
      <button type="button" onclick={() => (editing = false)}>Cancel</button>
      <button type="button" class="remove" onclick={() => save("")}>Remove</button>
    {:else}
      {@render actions()}
      <button type="button" class="end" onclick={edit}><Pencil size={14} aria-hidden="true" /> Change</button>
    {/if}
  </div>
{/if}

<style>
  .bad-text {
    color: var(--danger);
  }
  form {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
  input {
    flex: 1;
    min-width: 0;
  }
</style>
