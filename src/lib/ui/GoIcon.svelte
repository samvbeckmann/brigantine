<script lang="ts">
  // Go mode: everything a player's goal needs is in logic. One place, so it
  // looks the same in the Tracker, In Logic and the relay's page.
  import Icon from "@lucide/svelte/icons/goal";

  let { size = 14 }: { size?: number } = $props();
</script>

<Icon {size} aria-hidden="true" />
