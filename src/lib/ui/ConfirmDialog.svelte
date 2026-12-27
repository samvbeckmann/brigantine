<script lang="ts">
  // A modal yes/no question, for actions that spend something or reach
  // other players. Escape or the backdrop cancels.
  import type { Snippet } from "svelte";

  let {
    open,
    title,
    confirmLabel = "Confirm",
    onconfirm,
    oncancel,
    children,
  }: {
    open: boolean;
    title: string;
    confirmLabel?: string;
    onconfirm: () => void;
    oncancel: () => void;
    children: Snippet;
  } = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  oncancel={(e) => {
    e.preventDefault();
    oncancel();
  }}
  onclick={(e) => {
    if (e.target === dialog) oncancel();
  }}
  onkeydown={(e) => {
    // Escape closes this, not whatever is under it (a map popup).
    if (e.key === "Escape") e.stopPropagation();
  }}
>
  <div class="body">
    <h2>{title}</h2>
    <div class="text">{@render children()}</div>
    <div class="actions">
      <button onclick={oncancel}>Cancel</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={onconfirm}>{confirmLabel}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-card);
    background: var(--bg-panel);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.5);
    max-width: min(26rem, 90vw);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  .body {
    padding: var(--space-4) var(--space-5);
  }
  h2 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .text {
    font-size: var(--text-sm);
    color: var(--text-dim);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }
</style>
