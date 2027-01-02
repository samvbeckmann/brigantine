<script lang="ts">
  // The app icon, as in src-tauri/icons/source.svg; change both together.
  // Dev builds have a purple ring, like their window icon (icons/dev).
  const ring = import.meta.env.DEV ? "#a77bff" : "#4fb3c8";
  let { size = 22 }: { size?: number } = $props();
</script>

<svg viewBox="0 0 64 64" width={size} height={size} aria-hidden="true">
  <circle cx="32" cy="32" r="32" fill="#18181b" />
  <circle cx="32" cy="32" r="22" fill="none" stroke={ring} stroke-width="4.5" />
  <path d="M32 3L39 25L61 32L39 39L32 61L25 39L3 32L25 25Z" fill="#18181b" stroke="#18181b" stroke-width="5" stroke-linejoin="round" />
  <path d="M32 1L39 25L63 32L39 39L32 63L25 39L1 32L25 25Z" fill="#f4f4f5" />
  <circle cx="32" cy="32" r="4.5" fill="#18181b" />
</svg>

<style>
  svg {
    display: block;
    flex: none;
    /* Clicks go to what it sits in, so the title bar can be dragged by it. */
    pointer-events: none;
  }
</style>
