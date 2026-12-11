<script lang="ts">
  // A checkbox with its label: the one way on/off options look.
  import type { Snippet } from "svelte";

  let {
    checked,
    onchange,
    title,
    children,
  }: { checked: boolean; onchange: (on: boolean) => void; title?: string; children: Snippet } = $props();
</script>

<label class="toggle" {title}>
  <input type="checkbox" {checked} onchange={(e) => onchange((e.currentTarget as HTMLInputElement).checked)} />
  {@render children()}
</label>
