<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy, onMount } from "svelte";
  import { formatRp } from "$lib/format";
  import type { Shs, ShsDipakai } from "$lib/shs";
  import { toast } from "$lib/stores/toast";

  interface Props {
    tahunId: number;
    /** SHS untuk rekening ini tampil lebih dulu */
    rekening: string | null;
    dipakai: ShsDipakai | null;
    /** Kata pencarian awal, biasanya uraian item */
    usulan?: string;
    onpilih: (shs: Shs) => void;
    onlepas: () => void;
  }
  let { tahunId, rekening, dipakai, usulan = "", onpilih, onlepas }: Props = $props();

  let mencari = $state(false);
  let kata = $state("");
  let hasil = $state<Shs[]>([]);
  let selesai = $state(false);
  let tunda: ReturnType<typeof setTimeout> | undefined;
  let urutan = 0;

  onMount(() => { if (!dipakai) mulai(); });
  onDestroy(() => clearTimeout(tunda));

  function mulai() {
    mencari = true;
    kata = dipakai?.uraian ?? usulan;
    cari(0);
  }

  function cari(jeda = 250) {
    clearTimeout(tunda);
    const nomor = ++urutan;
    selesai = false;
    if (kata.trim().length < 2) { hasil = []; return; }
    tunda = setTimeout(async () => {
      try {
        const h = await invoke<Shs[]>("search_shs", {
          tahunAnggaranId: tahunId, query: kata, sumber: "semua", kodeRekening: rekening, limit: 50,
        });
        // Jawaban untuk ketikan yang sudah berubah diabaikan
        if (nomor === urutan) { hasil = h; selesai = true; }
      } catch (e) { toast.error(String(e)); }
    }, jeda);
  }

  function pilih(shs: Shs) {
    mencari = false;
    hasil = [];
    onpilih(shs);
  }

  function lepas() {
    onlepas();
    mulai();
  }
</script>

<div>
  <div class="label" style="margin-bottom:6px;">SHS</div>
  {#if dipakai && !mencari}
    <div class="dipakai">
      <div style="flex:1; min-width:0;">
        <div style="font-size:13px; font-weight:500;">{dipakai.uraian}</div>
        <div class="ket">
          <span class="lencana {dipakai.sumber}">{dipakai.sumber}</span>
          {formatRp(dipakai.harga)} / {dipakai.satuan} · <span style="font-family:monospace;">{dipakai.kode}</span>
        </div>
      </div>
      <button type="button" class="btn btn-primary" style="font-size:11px;" onclick={mulai}>Ganti SHS</button>
      <button type="button" class="btn btn-ghost" style="font-size:11px;" onclick={lepas} title="Item tetap ada, tetapi tidak terhubung ke SHS">Lepas</button>
    </div>
  {:else}
    <div style="display:flex; gap:8px;">
      <input class="input" style="flex:1;" aria-label="Cari SHS" bind:value={kata} oninput={() => cari()} placeholder="Cari nama, spesifikasi, atau kode SHS..." />
      {#if dipakai}
        <button type="button" class="btn btn-ghost" style="font-size:11px;" onclick={() => { mencari = false; }}>Batal ganti</button>
      {/if}
    </div>
    {#if hasil.length > 0}
      <div class="daftar">
        {#each hasil as s (s.id)}
          <button type="button" class="baris" class:aktif={s.id === dipakai?.id} onclick={() => pilih(s)}>
            <span style="flex:1; min-width:0;">
              <span style="display:block; font-size:13px; font-weight:500;">{s.uraian}</span>
              <span class="ket">
                <span class="lencana {s.sumber}">{s.sumber}</span>
                {s.jenis}{#if s.spesifikasi && s.spesifikasi !== "-"} · {s.spesifikasi}{/if}
              </span>
            </span>
            <span style="font-size:12px; text-align:right; white-space:nowrap; font-variant-numeric:tabular-nums;">
              {formatRp(s.harga)}<span class="ket" style="display:block;">/ {s.satuan}</span>
            </span>
          </button>
        {/each}
      </div>
    {:else if selesai}
      <div class="ket" style="margin-top:6px;">Tidak ada SHS yang cocok. Coba kata lain, atau isi sendiri di bawah.</div>
    {/if}
  {/if}
</div>

<style>
  .dipakai { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border: 1px solid var(--border); border-radius: 6px; background: var(--surface-2); }
  .ket { font-size: 11px; color: var(--text-2); }
  .daftar { margin-top: 6px; max-height: 240px; overflow-y: auto; border: 1px solid var(--border); border-radius: 6px; }
  .baris { width: 100%; display: flex; gap: 12px; align-items: baseline; padding: 8px 12px; text-align: left; background: none; border: none; border-bottom: 1px solid var(--border); color: var(--text); font-family: inherit; cursor: pointer; }
  .baris:last-child { border-bottom: none; }
  .baris:hover, .baris:focus-visible, .baris.aktif { background: var(--surface-2); }
  .lencana { font-size: 10px; padding: 1px 6px; border-radius: 3px; margin-right: 4px; border: 1px solid var(--warning); color: var(--warning); }
  .lencana.resmi { border-color: var(--success); color: var(--success); }
</style>
