<script lang="ts">
  // Shown by the map and item panels when no pack is loaded.
  import { pack } from "../pack/store.svelte";
</script>

<div class="empty">
  {#if pack.loading}
    <!-- PackLoading says so. -->
  {:else if pack.error}
    <p class="error">{pack.error}</p>
  {:else}
    <p>No pack loaded. Choose a PopTracker pack from the <strong>Pack</strong> menu.</p>
  {/if}
</div>

<style>
  .empty {
    box-sizing: border-box;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--space-5);
    text-align: center;
    color: var(--text-dim);
    font-size: var(--text-md);
  }
  .error {
    color: var(--danger);
  }
</style>
