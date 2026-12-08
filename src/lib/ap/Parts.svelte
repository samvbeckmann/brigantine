<script lang="ts">
  // Renders a message's styled pieces with Archipelago's colour conventions.
  import { HINT_STATUS_LABEL, itemClass, type Part } from "./types";

  let { parts }: { parts: Part[] } = $props();
</script>

{#each parts as p, i (i)}{#if p.type === "player"}<span class="player" class:me={p.me}>{p.text}</span
    >{:else if p.type === "item"}<span class={itemClass(p.flags)}>{p.text}</span
    >{:else if p.type === "location"}<span class="location">{p.text}</span
    >{:else if p.type === "entrance"}<span class="entrance">{p.text}</span
    >{:else if p.type === "hint_status"}<span class="hint-status s{p.status}" title={HINT_STATUS_LABEL[p.status]}>{p.text}</span
    >{:else if p.type === "color"}<span class="ap-color-{p.color}">{p.text}</span
    >{:else}{p.text}{/if}{/each}
