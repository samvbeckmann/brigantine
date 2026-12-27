<script lang="ts" module>
  export interface SelectOption<T> {
    value: T;
    label: string;
    /** Hover text for this choice. */
    title?: string;
    /** Extra classes, on the choice and on the button while it is chosen. */
    cls?: string;
  }
</script>

<script lang="ts" generics="T">
  // A dropdown drawn by the app, so its open list matches everything else
  // (a native <select> list is drawn by the system). Keyboard: arrows, Home,
  // End, Enter or Space to choose, Escape or Tab to close.
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import Check from "@lucide/svelte/icons/check";
  import { tick } from "svelte";

  let {
    value,
    options,
    onchange,
    label,
    title,
    disabled = false,
    compact = false,
    placeholder = "",
  }: {
    value: T;
    options: SelectOption<T>[];
    onchange: (v: T) => void;
    /** The accessible name. */
    label: string;
    title?: string | null;
    disabled?: boolean;
    /** Tighter padding, for table rows. */
    compact?: boolean;
    placeholder?: string;
  } = $props();

  const id = `sel-${Math.random().toString(36).slice(2, 9)}`;
  let open = $state(false);
  let active = $state(0);
  let button: HTMLButtonElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();
  let pos = $state({ left: 0, top: 0, width: 0, maxHeight: 0, up: false });

  const current = $derived(options.findIndex((o) => o.value === value));
  const shown = $derived(options[current]);

  /** Lists live on <body>, clear of panels that clip or transform; or on the
   *  open dialog the button is in, which covers everything outside it. */
  function portal(node: HTMLElement) {
    (button?.closest("dialog") ?? document.body).appendChild(node);
    return { destroy: () => node.remove() };
  }

  function place() {
    if (!button) return;
    const r = button.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 8;
    const above = r.top - 8;
    const up = below < 160 && above > below;
    pos = {
      left: r.left,
      top: up ? r.top - 2 : r.bottom + 2,
      width: r.width,
      maxHeight: Math.min(320, up ? above : below),
      up,
    };
  }

  async function show() {
    if (disabled || !options.length) return;
    place();
    active = Math.max(0, current);
    open = true;
    button?.focus(); // keys go to the button while the list is open
    await tick();
    list?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function close(refocus = true) {
    open = false;
    if (refocus) button?.focus();
  }

  function choose(i: number) {
    const o = options[i];
    close();
    if (o && o.value !== value) onchange(o.value);
  }

  function move(to: number) {
    active = Math.max(0, Math.min(options.length - 1, to));
    list?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function keydown(e: KeyboardEvent) {
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) {
        e.preventDefault();
        show();
      }
      return;
    }
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        move(active + 1);
        break;
      case "ArrowUp":
        e.preventDefault();
        move(active - 1);
        break;
      case "Home":
        e.preventDefault();
        move(0);
        break;
      case "End":
        e.preventDefault();
        move(options.length - 1);
        break;
      case "Enter":
      case " ":
        e.preventDefault();
        choose(active);
        break;
      case "Escape":
        // Closes the list, not whatever it sits in (a menu, a map popup).
        e.preventDefault();
        e.stopPropagation();
        close();
        break;
      case "Tab":
        close(false);
        break;
    }
  }

  // Outside presses close it; so does scrolling or resizing, which would
  // leave it floating away from its button.
  $effect(() => {
    if (!open) return;
    const down = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!button?.contains(t) && !list?.contains(t)) close(false);
    };
    const away = (e: Event) => {
      if (!list?.contains(e.target as Node)) close(false);
    };
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("scroll", away, true);
    window.addEventListener("resize", away);
    return () => {
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("scroll", away, true);
      window.removeEventListener("resize", away);
    };
  });
</script>

<button
  bind:this={button}
  type="button"
  class="select {shown?.cls ?? ''}"
  class:compact
  class:open
  role="combobox"
  aria-label={label}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={id}
  aria-activedescendant={open ? `${id}-${active}` : undefined}
  title={title ?? shown?.title ?? null}
  {disabled}
  onclick={() => (open ? close() : show())}
  onkeydown={keydown}
>
  <span class="value" class:placeholder={!shown}>{shown?.label ?? placeholder}</span>
  <ChevronDown class="chevron" size={14} aria-hidden="true" />
</button>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <ul
    bind:this={list}
    use:portal
    {id}
    class="select-list"
    class:up={pos.up}
    role="listbox"
    aria-label={label}
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:min-width="{pos.width}px"
    style:max-height="{pos.maxHeight}px"
    onclick={(e) => e.stopPropagation()}
  >
    {#each options as o, i (i)}
      <li
        id="{id}-{i}"
        data-i={i}
        role="option"
        aria-selected={i === current}
        class={o.cls ?? ""}
        class:active={i === active}
        title={o.title ?? null}
        onpointerenter={() => (active = i)}
        onpointerdown={(e) => e.preventDefault()}
        onclick={() => choose(i)}
      >
        <span class="label">{o.label}</span>
        {#if i === current}<Check size={13} aria-hidden="true" />{/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  /* Closed: the inputs' look, with the menus' chevron. */
  .select {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    max-width: 100%;
    text-align: left;
    color: var(--text);
  }
  .select.compact {
    min-height: 0;
    padding: 0 var(--space-1) 0 var(--space-2);
  }
  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .placeholder {
    color: var(--text-dim);
  }
  .select :global(svg) {
    flex: none;
    color: var(--text-dim);
  }

  /* Open: a list like the app's menus. */
  .select-list {
    position: fixed;
    z-index: 1000;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    overflow: auto;
    box-sizing: border-box;
    background: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
    font-size: var(--text-md);
    color: var(--text);
  }
  .select-list {
    animation: pop-in var(--motion-fast) var(--ease-out);
  }
  .select-list.up {
    transform: translateY(-100%);
    animation-name: pop-up;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius);
    cursor: pointer;
    white-space: nowrap;
  }
  li.active {
    background: var(--bg-float-hover);
  }
  li .label {
    flex: 1;
  }
  li :global(svg) {
    color: var(--accent);
  }
</style>
