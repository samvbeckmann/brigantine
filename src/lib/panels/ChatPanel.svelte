<script lang="ts">
  // Chat, server messages and command replies, with a send box. `!` commands
  // such as `!hint` are sent to the server like any chat line.
  import MessageLog from "../ap/MessageLog.svelte";
  import Select from "../ui/Select.svelte";
  import { ap } from "../ap/store.svelte";
  import type { PanelDef } from "../panels";
  import { apClient } from "../ap/client";
  import type { LogEntry } from "../ap/types";

  const CHAT_KINDS = new Set<LogEntry["kind"]>(["chat", "system", "command", "local"]);
  const HISTORY_LIMIT = 50;

  let text = $state("");
  let error: string | null = $state(null);
  let history: string[] = [];
  let historyPos = -1;

  async function send(e: Event) {
    e.preventDefault();
    const line = text.trim();
    if (!line || ap.chatAs === null) return;
    try {
      error = null;
      await apClient.say(ap.chatAs, line);
      history = [line, ...history.filter((h) => h !== line)].slice(0, HISTORY_LIMIT);
      historyPos = -1;
      text = "";
    } catch (err) {
      error = String(err);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowUp" && history.length) {
      historyPos = Math.min(historyPos + 1, history.length - 1);
      text = history[historyPos];
      e.preventDefault();
    } else if (e.key === "ArrowDown" && historyPos >= 0) {
      historyPos -= 1;
      text = historyPos >= 0 ? history[historyPos] : "";
      e.preventDefault();
    }
  }

  // The dock passes every panel its definition; this one does not need it.
  let { def: _def }: { def: PanelDef } = $props();
</script>

<MessageLog include={(e) => CHAT_KINDS.has(e.kind)} empty="Connect a slot to see chat.">
  <form class="send" onsubmit={send}>
    {#if ap.connected.length > 1}
      <Select label="Send as" value={ap.chatAs} options={ap.connected.map((s) => ({ value: s.id as number | null, label: s.name }))} onchange={(v) => (ap.chatAs = v)} />
    {/if}
    <input
      bind:value={text}
      onkeydown={onKey}
      placeholder={ap.chatAs === null ? "Not connected" : "Message, or !command (try !help)"}
      disabled={ap.chatAs === null}
      aria-label="Chat message"
    />
    <button type="submit" disabled={ap.chatAs === null || !text.trim()}>Send</button>
  </form>
  {#if error}<p class="error">{error}</p>{/if}
</MessageLog>

<style>
  .send {
    display: flex;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-2);
    border-top: 1px solid var(--border);
  }
  .send input {
    flex: 1;
    min-width: 0;
  }
  .error {
    margin: 0 var(--space-3) var(--space-2);
    color: var(--danger);
    font-size: var(--text-sm);
  }
</style>
