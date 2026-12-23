<script lang="ts">
  import type { KodeShs } from "$lib/shs";
  import { toast } from "$lib/stores/toast";

  /** Kode barang sebuah SHS untuk dicari di SIPD. Klik kodenya untuk menyalin. */
  let { shs }: { shs: KodeShs } = $props();

  async function salin(kode: string) {
    try {
      await navigator.clipboard.writeText(kode);
      toast.success(`Kode ${kode} disalin`);
    } catch {
      toast.error("Kode tidak bisa disalin. Pilih teksnya lalu tekan Ctrl+C.");
    }
  }
</script>

<div class="kode-shs">
  {#if shs.resmi}
    <button type="button" onclick={() => salin(shs.kode)} title="Klik untuk menyalin kode SHS{shs.id_sipd ? ` · ID Standar Harga ${shs.id_sipd}` : ''}">
      <span class="nama">Kode</span>{shs.kode}
    </button>
    {#if shs.kode_kelompok && shs.kode_kelompok !== shs.kode}
      <button type="button" onclick={() => salin(shs.kode_kelompok!)} title="Klik untuk menyalin kode kelompok barang{shs.uraian_kelompok ? ` · ${shs.uraian_kelompok}` : ''}">
        <span class="nama">Kelompok</span>{shs.kode_kelompok}
      </button>
    {/if}
    {#if shs.kode_lain.length}
      <span class="ragu" title={shs.kode_lain.join("\n")}>Ada {shs.kode_lain.length} kode lain untuk barang dan harga yang sama, cocokkan dulu di SIPD</span>
    {/if}
  {:else}
    <span class="ragu">SHS rencana, kodenya belum ada di SIPD</span>
  {/if}
</div>

<style>
  .kode-shs { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; margin-top: 4px; }
  button {
    font-family: monospace; font-size: 11px; color: var(--text); cursor: pointer; user-select: text;
    background: var(--surface-2); border: 1px solid var(--border); border-radius: 3px; padding: 1px 6px;
  }
  button:hover, button:focus-visible { border-color: var(--accent); }
  .nama { font-family: "Plus Jakarta Sans", sans-serif; font-size: 10px; color: var(--text-2); margin-right: 5px; }
  .ragu { font-size: 11px; color: #b45309; }
</style>
