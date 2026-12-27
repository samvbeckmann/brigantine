<script lang="ts">
  // Drop a PopTracker pack's zip anywhere on the window to add it to
  // Brigantine's own pack folder. Tauri's file drop is off (it would take
  // drops away from the panel docking), so this uses the page's own drop
  // events and sends the file's bytes.
  import { X } from "@lucide/svelte";
  import { shell } from "../shell.svelte";
  import { packClient } from "./client";
  import { pack } from "./store.svelte";
  import type { PackInfo } from "./types";

  let { onopen }: { onopen: (choice: { path: string; variant: string }) => void } = $props();

  let over = $state(false);
  let depth = 0;
  type Notice = { id: number; kind: "busy" | "ok" | "error"; text: string; info?: PackInfo };
  let nextId = 0;
  let notices: Notice[] = $state([]);

  const hasFiles = (e: DragEvent) => !!e.dataTransfer && [...e.dataTransfer.types].includes("Files");

  function enter(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth++;
    over = true;
  }
  function overFn(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.dataTransfer!.dropEffect = "copy";
  }
  function leave(e: DragEvent) {
    if (!hasFiles(e)) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) over = false;
  }

  function drop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    over = false;
    const items = [...(e.dataTransfer?.items ?? [])].filter((i) => i.kind === "file");
    for (const item of items) {
      const file = item.getAsFile();
      if (!file) continue;
      if (item.webkitGetAsEntry?.()?.isDirectory) {
        say({ kind: "error", text: `${file.name} is a folder. Drop the pack's .zip file instead.` });
      } else void add(file);
    }
  }

  async function add(file: File) {
    const lower = file.name.toLowerCase();
    if (lower.endsWith(".apworld")) {
      say({
        kind: "error",
        text: `${file.name} is an Archipelago world, not a PopTracker pack. Universal Tracker reads worlds from Archipelago's custom_worlds folder.`,
      });
    } else if (!lower.endsWith(".zip")) {
      say({ kind: "error", text: `${file.name} isn't a pack. PopTracker packs are .zip files.` });
    } else {
      const busy = say({ kind: "busy", text: `Adding ${file.name}…` });
      try {
        const info = await packClient.importZip(file);
        replace(busy, { kind: "ok", text: `Added ${info.name}${info.version ? ` ${info.version}` : ""} to your packs.`, info });
        await pack.refreshLibrary();
      } catch (err) {
        replace(busy, { kind: "error", text: String(err) });
      }
    }
  }
  shell.addPacks = async (files) => {
    for (const f of files) await add(f);
  };

  /** Adds a note; returns its id. */
  function say(n: Omit<Notice, "id">): number {
    const id = nextId++;
    notices = [...notices, { ...n, id }];
    return id;
  }
  function replace(id: number, n: Omit<Notice, "id">) {
    notices = notices.map((x) => (x.id === id ? { ...n, id } : x));
  }
  function dismiss(n: Notice) {
    notices = notices.filter((x) => x.id !== n.id);
  }
</script>

<svelte:window ondragenter={enter} ondragover={overFn} ondragleave={leave} ondrop={drop} />

{#if over}
  <div class="drop" aria-hidden="true">
    <div class="drop-box">
      <strong>Drop a PopTracker pack to add it</strong>
      <span class="dim">The .zip is saved to Brigantine's pack folder.</span>
    </div>
  </div>
{/if}

{#if notices.length}
  <div class="notices" role="status">
    {#each notices as n (n.id)}
      <div class="notice {n.kind}">
        <div class="text">
          <span>{n.text}</span>
          {#if n.info}
            <div class="actions">
              {#each n.info.variants as v (v.uid)}
                <button
                  onclick={() => {
                    onopen({ path: n.info!.path, variant: v.uid });
                    dismiss(n);
                  }}>Open{n.info.variants.length > 1 ? ` ${v.display_name}` : ""}</button
                >
              {/each}
            </div>
          {/if}
        </div>
        {#if n.kind !== "busy"}
          <button class="icon" aria-label="Dismiss" onclick={() => dismiss(n)}><X size={14} aria-hidden="true" /></button>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .drop {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgb(0 0 0 / 0.45);
    pointer-events: none;
    animation: fade-in var(--motion) var(--ease-out);
  }
  .drop-box {
    animation: grow-in var(--motion) var(--ease-out);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-6);
    border: 2px dashed var(--accent);
    border-radius: var(--radius-card);
    background: var(--bg-panel);
  }
  .notices {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    z-index: 999;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-width: 24rem;
  }
  .notice {
    animation: pop-up var(--motion) var(--ease-out);
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    background: var(--bg-panel);
  }
  .notice.ok {
    border-color: var(--accent);
  }
  .notice.error {
    border-color: var(--danger);
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }
  .icon {
    flex: none;
    padding: var(--space-1);
    line-height: 0;
  }
  .dim {
    color: var(--text-dim);
  }
</style>
