<script lang="ts">
  // A folder of the relay's Archipelago install: list, upload, remove.
  import { onMount } from "svelte";
  import ConfirmDialog from "../lib/ui/ConfirmDialog.svelte";
  import { admin } from "./api.svelte";

  let { kind, title, accept, note }: { kind: "yamls" | "apworlds"; title: string; accept: string; note: string } = $props();

  interface Entry {
    name: string;
    size: number;
    version: string | null;
  }
  let files: Entry[] = $state([]);
  let folder = $state("");
  let error = $state("");
  let busy = $state("");
  /** Waiting for a yes: files that would replace others, or one to remove. */
  let replacing: File[] | null = $state(null);
  let removing: string | null = $state(null);
  let picker: HTMLInputElement | undefined = $state();

  async function load() {
    try {
      const r = await admin.get<{ folder: string; files: Entry[] }>(`files/${kind}`);
      files = r.files;
      folder = r.folder;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  onMount(load);

  const has = (name: string) => files.some((f) => f.name.toLowerCase() === name.toLowerCase());
  function picked() {
    const list = [...(picker?.files ?? [])];
    if (picker) picker.value = "";
    if (list.some((f) => has(f.name))) replacing = list;
    else void upload(list);
  }

  async function upload(list: File[]) {
    replacing = null;
    error = "";
    for (const f of list) {
      busy = `Uploading ${f.name}…`;
      try {
        await admin.act("PUT", `files/${kind}/${encodeURIComponent(f.name)}`, f);
      } catch (e) {
        error = `${f.name}: ${(e as Error).message}`;
        break;
      }
    }
    busy = "";
    await load();
  }

  async function remove(name: string) {
    removing = null;
    error = "";
    try {
      await admin.act("DELETE", `files/${kind}/${encodeURIComponent(name)}`);
    } catch (e) {
      error = (e as Error).message;
    }
    await load();
  }

  const size = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);
</script>

<section class="card">
  <h2>{title}</h2>
  <p class="dim">{note}</p>
  {#if files.length}
    <table class="list">
      <tbody>
        {#each files as f (f.name)}
          <tr>
            <td>{f.name}{#if f.version}<span class="dim version">{f.version}</span>{/if}</td>
            <td class="dim num">{size(f.size)}</td>
            <td class="end"><button class="danger" aria-label="Remove {f.name}" onclick={() => (removing = f.name)}>Remove</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if folder}
    <p class="dim">None yet.</p>
  {/if}
  <div class="row up">
    <button disabled={!!busy} onclick={() => picker?.click()}>Upload…</button>
    <input bind:this={picker} type="file" multiple {accept} hidden onchange={picked} />
    <span class="dim">{busy || folder}</span>
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
</section>

<ConfirmDialog open={!!replacing} title="Replace files?" confirmLabel="Replace" onconfirm={() => upload(replacing ?? [])} oncancel={() => (replacing = null)}>
  Already there: {(replacing ?? []).filter((f) => has(f.name)).map((f) => f.name).join(", ")}. The old versions are not kept.
</ConfirmDialog>
<ConfirmDialog open={!!removing} title="Remove {removing}?" confirmLabel="Remove" onconfirm={() => remove(removing!)} oncancel={() => (removing = null)}>
  The file is deleted from the relay's Archipelago folder, which other programs on that machine may use too. This can't be undone.
</ConfirmDialog>

<style>
  .up {
    margin-top: var(--space-4);
    font-size: var(--text-md);
  }
  .version {
    margin-left: var(--space-3);
  }
  td:first-child {
    width: 60%;
    overflow-wrap: anywhere;
  }
</style>
