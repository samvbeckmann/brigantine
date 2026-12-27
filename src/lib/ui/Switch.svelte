<script lang="ts">
  // An on/off option as a row: what it is on the left, a switch on the
  // right. The whole row can be clicked. Menus use Toggle instead.
  import type { Snippet } from "svelte";

  let {
    checked,
    onchange,
    label,
    children,
  }: {
    checked: boolean;
    onchange: (on: boolean) => void;
    label: string;
    /** What the option does, when its name does not say it all. */
    children?: Snippet;
  } = $props();
  const id = $props.id();
</script>

<label class="setting">
  <span class="what">
    <span class="name"><span id="{id}-name">{label}</span></span>
    {#if children}<span class="does" id="{id}-does">{@render children()}</span>{/if}
  </span>
  <input
    type="checkbox"
    role="switch"
    aria-labelledby="{id}-name"
    aria-describedby={children ? `${id}-does` : undefined}
    {checked}
    onchange={(e) => onchange(e.currentTarget.checked)}
  />
</label>

<style>
  label {
    cursor: pointer;
    transition: background-color var(--motion-fast) ease-out;
  }
  label:hover {
    background: var(--bg-hover);
  }
  input {
    appearance: none;
    flex-shrink: 0;
    position: relative;
    width: 34px;
    height: 20px;
    margin: 0;
    padding: 0;
    border: none;
    border-radius: var(--radius-pill);
    background: #3f3f47;
    cursor: pointer;
    transition: background-color var(--motion) var(--ease-out);
  }
  input::before {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text);
    transition: translate var(--motion) var(--ease-out);
  }
  input:checked {
    background: var(--accent);
  }
  input:checked::before {
    translate: 14px;
    background: var(--accent-text);
  }
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  @media (forced-colors: active) {
    input {
      border: 1px solid;
    }
    input::before {
      background: ButtonText;
    }
    input:checked::before {
      background: Highlight;
    }
  }
</style>
