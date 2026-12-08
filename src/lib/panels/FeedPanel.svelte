<script lang="ts">
  // Item sends and hints: every one in the multiworld ("feed"), or only those
  // to or from the user's slots ("personal").
  import MessageLog from "../ap/MessageLog.svelte";
  import type { PanelDef } from "../panels";

  let { def }: { def: PanelDef } = $props();
  const personal = $derived(def.id === "personal");
</script>

<MessageLog
  include={(e) => (e.kind === "item" || e.kind === "hint") && (!personal || e.personal)}
  empty={personal ? "Items and hints for your slots appear here." : "Items sent in the multiworld appear here."}
/>
