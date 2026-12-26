<script lang="ts">
  import Modal from "./Modal.svelte";

  interface Pilihan { kode: string; uraian: string; ket?: string; }
  interface Props {
    open: boolean;
    judul: string;
    daftar: Pilihan[];
    /** Tampil lebih dulu selama belum ada yang dicari */
    saran?: Pilihan[];
    keterangan?: string;
    onpilih: (kode: string) => void;
    onclose: () => void;
  }
  let { open, judul, daftar, saran = [], keterangan = "", onpilih, onclose }: Props = $props();

  const BATAS = 60;
  let kata = $state("");
  $effect(() => { if (open) kata = ""; });

  const hasil = $derived.by(() => {
    const k = kata.toLowerCase().split(/\s+/).filter(Boolean);
    if (!open || k.length === 0) return [];
    return daftar.filter(d => {
      const teks = `${d.kode} ${d.uraian}`.toLowerCase();
      return k.every(x => teks.includes(x));
    });
  });
  const tampil = $derived(kata.trim() ? hasil.slice(0, BATAS) : saran);
</script>

<Modal {open} {judul} lebar={680} {onclose}>
  {#if keterangan}<p class="ket" style="margin-bottom:12px;">{keterangan}</p>{/if}
  <input class="input" aria-label="Cari kode atau nama" placeholder="Cari nama atau kode, mis. kebersihan" bind:value={kata} />
  {#if !kata.trim() && saran.length > 0}<div class="label" style="margin:14px 0 6px;">Saran</div>{/if}
  {#if tampil.length > 0}
    <div class="daftar">
      {#each tampil as d}
        <button type="button" class="baris" onclick={() => onpilih(d.kode)}>
          <span class="kode">{d.kode}</span>
          <span style="flex:1; min-width:0;">{d.uraian}{#if d.ket}<span class="ket" style="display:block;">{d.ket}</span>{/if}</span>
        </button>
      {/each}
    </div>
    {#if hasil.length > BATAS}<p class="ket" style="margin-top:8px;">Tampil {BATAS} dari {hasil.length}. Tambah kata pencarian untuk mempersempit.</p>{/if}
  {:else if kata.trim()}
    <p class="ket" style="margin-top:12px;">Tidak ada yang cocok. Coba kata lain.</p>
  {/if}
</Modal>

<style>
  .ket { font-size: 12px; color: var(--text-2); }
  .daftar { margin-top: 10px; max-height: 46vh; overflow-y: auto; border: 1px solid var(--border); border-radius: 6px; }
  .baris { width: 100%; display: flex; gap: 14px; align-items: baseline; padding: 8px 12px; text-align: left; font-size: 13px; background: none; border: none; border-bottom: 1px solid var(--border); color: var(--text); font-family: inherit; cursor: pointer; }
  .baris:last-child { border-bottom: none; }
  .baris:hover, .baris:focus-visible { background: var(--surface-2); }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); white-space: nowrap; }
</style>
