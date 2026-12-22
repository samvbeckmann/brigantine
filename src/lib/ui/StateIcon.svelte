<script lang="ts" module>
  export type StateKind = "in" | "break" | "out" | "inspect" | "done" | "skipped";
  export const STATE_LABEL: Record<StateKind, string> = {
    in: "In logic",
    break: "Sequence break",
    out: "Out of logic",
    inspect: "Can be looked at",
    done: "Checked",
    skipped: "Skipped",
  };
</script>

<script lang="ts">
  // A check's logic state as a shape, so it never rests on color alone:
  // check, !, a ban sign, an eye for look-only, a gray check once done, and a
  // skip mark for checks the user chose to skip.
  // Colored by the caller (currentColor).
  import InLogicIcon from "@lucide/svelte/icons/circle-check";
  import BreakIcon from "@lucide/svelte/icons/circle-exclamation-point";
  import OutIcon from "@lucide/svelte/icons/ban";
  import InspectIcon from "@lucide/svelte/icons/eye";
  import SkippedIcon from "@lucide/svelte/icons/circle-chevron-right";

  let { kind, size = 13 }: { kind: StateKind; size?: number } = $props();
</script>

{#if kind === "out"}<OutIcon {size} aria-hidden="true" />{:else if kind === "break"}<BreakIcon {size} aria-hidden="true" />{:else if kind === "inspect"}<InspectIcon {size} aria-hidden="true" />{:else if kind === "skipped"}<SkippedIcon {size} aria-hidden="true" />{:else}<InLogicIcon {size} aria-hidden="true" />{/if}
