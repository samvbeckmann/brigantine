<script lang="ts">
  // In a check's details: that it is excluded, and what that means. Boxed
  // like the logic explanation below it, edged in its mark's color.
  import ExcludedIcon from "@lucide/svelte/icons/package-x";
</script>

<div class="note">
  <span class="note-head"><ExcludedIcon size={13} aria-hidden="true" /> Excluded</span>
  <p>Will not hold progression.</p>
</div>

<style>
  .note {
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3);
    margin: var(--space-1) 0 var(--space-2);
    border-left: 2px solid var(--excluded);
    background: var(--bg-field);
    border-radius: 0 var(--radius) var(--radius) 0;
  }
  p {
    margin: var(--space-1) 0 0;
  }
  .note-head {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-weight: 600;
    color: var(--excluded);
  }
</style>
