<script lang="ts">
  // Item sends, hints and DeathLink deaths: every one in the multiworld
  // ("feed"), or only those to or from the user's slots ("personal").
  import MessageLog from "../ap/MessageLog.svelte";
  import type { PanelDef } from "../panels";

  let { def }: { def: PanelDef } = $props();
  const personal = $derived(def.id === "personal");
  const FEED_KINDS = new Set(["item", "hint", "death_link", "logic"]);
</script>

<MessageLog
  include={(e) => FEED_KINDS.has(e.kind) && (!personal || e.personal)}
  empty={personal ? "Items and hints for your slots appear here." : "Items sent in the multiworld appear here."}
/>
