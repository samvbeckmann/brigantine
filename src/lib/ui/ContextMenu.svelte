<script lang="ts">
  // Brigantine's right-click menu, in place of the web view's. It offers the
  // editing commands in a field, Copy on selected text, and whatever the
  // thing under the pointer adds (see context.ts). With nothing to offer it
  // does not open.
  import { tick } from "svelte";
  import CopyIcon from "@lucide/svelte/icons/copy";
  import CutIcon from "@lucide/svelte/icons/scissors";
  import PasteIcon from "@lucide/svelte/icons/clipboard-paste";
  import SelectIcon from "@lucide/svelte/icons/text-select";
  import { copyText, offered, type ContextItem } from "./context";

  type Field = HTMLInputElement | HTMLTextAreaElement;
  const TEXT = ["text", "search", "url", "tel", "password", "email", "number"];

  let groups: ContextItem[][] = $state.raw([]);
  let menu: HTMLElement | undefined = $state();
  /** What had the focus, to give it back. */
  let from: HTMLElement | null = null;

  function fieldAt(el: Element | null): Field | null {
    const f = el?.closest("input, textarea") as Field | null;
    return f && !f.disabled && (f instanceof HTMLTextAreaElement || TEXT.includes(f.type)) ? f : null;
  }

  function editing(f: Field): ContextItem[] {
    // Some types, like numbers, do not say what is selected.
    const chosen = f.selectionStart === null || f.selectionStart !== f.selectionEnd;
    const secret = f.type === "password";
    // Through the browser's own commands, so undo and the field's events work.
    return [
      { label: "Cut", icon: CutIcon, keys: "Ctrl+X", disabled: !chosen || secret || f.readOnly, run: () => document.execCommand("cut") },
      { label: "Copy", icon: CopyIcon, keys: "Ctrl+C", disabled: !chosen || secret, run: () => document.execCommand("copy") },
      {
        label: "Paste",
        icon: PasteIcon,
        keys: "Ctrl+V",
        disabled: f.readOnly,
        run: () => {
          navigator.clipboard
            .readText()
            .then((t) => {
              f.focus();
              if (t) document.execCommand("insertText", false, t);
            })
            .catch(console.error);
        },
      },
      { label: "Select all", icon: SelectIcon, keys: "Ctrl+A", disabled: !f.value, run: () => f.select() },
    ];
  }

  function itemsFor(target: Element): ContextItem[][] {
    const field = fieldAt(target);
    if (field) return [editing(field)];
    const sel = getSelection();
    const text = sel && !sel.isCollapsed && sel.containsNode(target, true) ? sel.toString() : "";
    const copy: ContextItem[] = text.trim() ? [{ label: "Copy", icon: CopyIcon, keys: "Ctrl+C", run: () => copyText(text) }] : [];
    return [copy, offered(target)].filter((g) => g.length);
  }

  async function open(e: MouseEvent) {
    // The web view's own menu, for development.
    if (import.meta.env.DEV && e.ctrlKey) return;
    e.preventDefault();
    const target = e.target as Element;
    if (menu?.contains(target)) return;
    close();
    const found = itemsFor(target);
    if (!found.length) return;
    from = document.activeElement as HTMLElement | null;
    groups = found;
    await tick();
    if (!menu) return;
    // Inside an open dialog, as nothing outside one can be clicked; and as a
    // popover, so no panel or dialog cuts it off.
    (target.closest("dialog[open]") ?? document.body).append(menu);
    menu.showPopover();
    const { offsetWidth: w, offsetHeight: h } = menu;
    const x = e.clientX + w + 8 > innerWidth ? e.clientX - w : e.clientX;
    const y = e.clientY + h + 8 > innerHeight ? e.clientY - h : e.clientY;
    menu.style.left = `${Math.max(8, x)}px`;
    menu.style.top = `${Math.max(8, y)}px`;
    menu.focus({ preventScroll: true });
  }

  function close(refocus = false) {
    if (!groups.length) return;
    groups = [];
    if (refocus && from?.isConnected) from.focus({ preventScroll: true });
    from = null;
  }

  function choose(i: number) {
    const item = groups.flat()[i];
    if (!item || item.disabled) return;
    close(true);
    item.run();
  }

  /** Handles the menu's events before anything else sees them: a click in it
   *  must not count as one outside an open menu, nor Escape close more. */
  function own(el: HTMLElement) {
    const stop = (e: Event) => e.stopPropagation();
    const click = (e: MouseEvent) => {
      e.stopPropagation();
      const b = (e.target as Element).closest<HTMLElement>("[data-i]");
      if (b) choose(Number(b.dataset.i));
    };
    const key = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (e.key === "Escape" || e.key === "Tab") {
        e.preventDefault();
        close(true);
        return;
      }
      const all = [...el.querySelectorAll<HTMLButtonElement>("[data-i]:not(:disabled)")];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      const to = { ArrowDown: at + 1, ArrowUp: at < 0 ? all.length - 1 : at - 1, Home: 0, End: all.length - 1 }[e.key];
      if (to === undefined) return;
      e.preventDefault();
      all[(to + all.length) % all.length]?.focus();
    };
    for (const t of ["pointerdown", "mousedown", "pointerup", "mouseup"]) el.addEventListener(t, stop);
    el.addEventListener("click", click);
    el.addEventListener("keydown", key);
  }

  function outside(e: Event) {
    if (menu && !menu.contains(e.target as Node)) close();
  }
</script>

<svelte:window oncontextmenu={open} onpointerdowncapture={outside} onwheelcapture={outside} onresize={() => close()} onblur={() => close()} />

{#if groups.length}
  <div class="menu context-menu" role="menu" tabindex="-1" popover="manual" bind:this={menu} use:own>
    {#each groups as group, g (g)}
      {@const before = groups.slice(0, g).flat().length}
      {#if g}<hr />{/if}
      {#each group as item, i (i)}
        <button role="menuitem" data-i={before + i} disabled={item.disabled}>
          {#if item.icon}<span class="icon" aria-hidden="true"><item.icon size={14} /></span>{/if}
          <span class="label">{item.label}</span>
          {#if item.keys}<span class="keys">{item.keys}</span>{/if}
        </button>
      {/each}
    {/each}
  </div>
{/if}

<style>
  .context-menu {
    position: fixed;
    inset: auto;
    margin: 0;
    min-width: 11rem;
    box-sizing: border-box;
    color: var(--text);
    font: inherit;
    font-size: var(--text-md);
    outline: none;
    overflow: visible;
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .icon {
    display: inline-flex;
    color: var(--text-dim);
  }
  .label {
    flex: 1;
  }
  .keys {
    padding-left: var(--space-4);
    font-size: var(--text-xs);
    color: var(--text-dim);
  }
  button:disabled {
    opacity: 0.5;
  }
</style>
