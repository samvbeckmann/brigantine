<script lang="ts">
  // Covers a panel's old pack while the next one loads, which can take a
  // few seconds. Quick loads finish before it shows. Its parent is
  // positioned.
  import Loader from "@lucide/svelte/icons/loader-circle";
  import { pack } from "./store.svelte";
</script>

{#if pack.loading}
  <div class="loading" role="status">
    <span class="spin"><Loader size={18} aria-hidden="true" /></span>
    Loading {pack.loadingName ?? "pack"}…
  </div>
{/if}

<style>
  .loading {
    position: absolute;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-5);
    background: color-mix(in srgb, var(--bg-panel) 88%, transparent);
    font-size: var(--text-md);
    animation: fade-in var(--motion) 120ms var(--ease-out) backwards;
  }
  .spin {
    display: inline-flex;
    color: var(--accent);
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
</style>
