<script lang="ts">
  import type { Snippet } from "svelte";

  /** Isinya tombol atau tautan berkelas "pilihan-menu". */
  let { label, children }: { label: string; children: Snippet } = $props();

  let buka = $state(false);
  let wadah = $state<HTMLElement>();
</script>

<svelte:window
  onclick={(e) => { if (buka && !wadah?.contains(e.target as Node)) buka = false; }}
  onkeydown={(e) => { if (e.key === "Escape") buka = false; }}
/>

<div class="wadah" bind:this={wadah}>
  <button class="btn btn-ghost" style="font-size:12px;" aria-expanded={buka} onclick={() => buka = !buka}>{label} <span aria-hidden="true">▾</span></button>
  {#if buka}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="isi" onclick={() => buka = false}>{@render children()}</div>
  {/if}
</div>

<style>
  .wadah { position: relative; }
  .isi {
    position: absolute; right: 0; top: calc(100% + 4px); z-index: 20;
    min-width: 270px; padding: 4px;
    background: var(--surface); border: 1px solid var(--border); border-radius: 8px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.3);
  }
  .isi :global(.pilihan-menu) {
    display: block; width: 100%; padding: 8px 10px; border: none; border-radius: 6px;
    background: none; color: var(--text); font: inherit; font-size: 13px; text-align: left;
    text-decoration: none; cursor: pointer;
  }
  .isi :global(.pilihan-menu:hover), .isi :global(.pilihan-menu:focus-visible) { background: var(--surface-2); }
</style>
