<script lang="ts">
  // A whole number that counts to its new value instead of jumping, and
  // glows briefly in the color around it when it changes.
  import { Tween } from "svelte/motion";
  import { cubicOut } from "svelte/easing";

  let { value }: { value: number } = $props();

  const shown = new Tween(0, { duration: 500, easing: cubicOut });
  let first = true;
  let pulse = $state(0);
  $effect(() => {
    const v = value;
    if (first) {
      // No count-up when the panel first appears.
      first = false;
      void shown.set(v, { duration: 0 });
      return;
    }
    if (v !== shown.target) {
      pulse++;
      void shown.set(v);
    }
  });
</script>

{#key pulse}<span class="num count" class:pulse={pulse > 0}>{Math.round(shown.current)}</span>{/key}

<style>
  .count {
    display: inline-block;
  }
  .pulse {
    animation: pulse 700ms ease-out;
  }
  @keyframes pulse {
    0% {
      transform: scale(1.25);
      text-shadow: 0 0 6px currentColor;
    }
    100% {
      transform: scale(1);
      text-shadow: none;
    }
  }
</style>
