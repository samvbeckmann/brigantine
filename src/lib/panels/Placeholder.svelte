<script lang="ts">
  import type { PanelDef } from "../panels";

  let { def }: { def: PanelDef } = $props();
</script>

<div class="placeholder">
  <h2>{def.title}</h2>
  <p>{def.blurb}</p>
  <span class="badge">Milestone {def.milestone}</span>
</div>

<style>
  .placeholder {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    padding: 1rem;
    text-align: center;
    color: var(--text-dim);
    overflow: auto;
  }
  h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
    color: var(--text);
  }
  p {
    margin: 0;
    max-width: 28rem;
    font-size: 0.85rem;
  }
  .badge {
    font-size: 0.7rem;
    padding: 0.1rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 999px;
  }
</style>
