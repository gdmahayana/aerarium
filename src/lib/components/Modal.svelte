<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    open: boolean;
    judul: string;
    lebar?: number;
    onclose: () => void;
    children: Snippet;
  }
  let { open, judul, lebar = 560, onclose, children }: Props = $props();

  function onKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      e.preventDefault();
      onclose();
    }
  }

  /** Mulai dari isian pertama, dan kembali ke tombol pembukanya setelah ditutup. */
  function fokus(el: HTMLElement) {
    const asal = document.activeElement as HTMLElement | null;
    if (!el.contains(asal)) (el.querySelector<HTMLElement>("input, select, textarea") ?? el).focus();
    return { destroy: () => asal?.focus({ preventScroll: true }) };
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if open}
  <!-- Klik di luar kotak sengaja tidak menutup, supaya isian yang belum disimpan tidak hilang -->
  <div class="latar">
    <div class="kotak" role="dialog" tabindex="-1" use:fokus aria-modal="true" aria-label={judul} style="width:{lebar}px;">
      <div class="kepala">
        <h3>{judul}</h3>
        <button class="tutup" onclick={onclose} aria-label="Tutup">✕</button>
      </div>
      {@render children()}
    </div>
  </div>
{/if}

<style>
  .latar {
    position: fixed; inset: 0; z-index: 100;
    background: rgba(0, 0, 0, 0.55);
    display: flex; align-items: center; justify-content: center;
  }
  .kotak {
    max-width: calc(100vw - 48px);
    max-height: 90vh; overflow-y: auto;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 20px 24px 24px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.35);
  }
  .kepala { display: flex; justify-content: space-between; align-items: center; margin-bottom: 16px; }
  .kotak:focus { outline: none; }
  h3 { font-size: 15px; font-weight: 700; color: var(--text); margin: 0; }
  .tutup {
    background: none; border: none; cursor: pointer; font-size: 14px;
    color: var(--text-3); padding: 4px 6px; border-radius: 4px; font-family: inherit;
  }
  .tutup:hover { background: var(--surface-2); color: var(--text); }
</style>
