<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { formatRp } from "$lib/format";
  import { selisihKas, type AnggaranKas } from "$lib/kas";
  import { namaBulan, type DaftarKredit } from "$lib/kredit";
  import { toast } from "$lib/stores/toast";
  import { formatTanggal, type Penetapan } from "$lib/tag";
  import Modal from "./Modal.svelte";

  let { anggaranId, penetapan, onclose }: { anggaranId: number; penetapan: Penetapan[]; onclose: () => void } = $props();

  let kas = $state<AnggaranKas | null>(null);
  let kredit = $state<DaftarKredit | null>(null);
  /** 0 berarti tanpa realisasi */
  let bulan = $state(0);
  let sibuk = $state(false);
  /** Ditampilkan di sini, bukan toast, karena bisa memuat daftar rekening yang perlu dicatat */
  let galat = $state("");

  const dpa = $derived(penetapan.find(p => p.id === kas?.dasar.penetapan_id) ?? null);
  const baris = $derived(kas?.sub.flatMap(s => s.rekening) ?? []);
  const total = $derived(baris.reduce((n, b) => n + b.anggaran, 0));
  const beda = $derived(baris.filter(b => selisihKas(b) !== 0).length);
  const realisasi = $derived(kredit?.baris.reduce((n, k) => n + (k.bulan[bulan - 1] ?? 0), 0) ?? 0);

  onMount(async () => {
    try {
      [kas, kredit] = await Promise.all([
        invoke<AnggaranKas>("get_anggaran_kas", { anggaranId }),
        invoke<DaftarKredit>("get_kredit", { anggaranId }),
      ]);
      bulan = kredit.laporan.at(-1)?.bulan ?? 0;
    } catch (e) { galat = String(e); }
  });

  async function simpan() {
    if (sibuk || !kas) return;
    sibuk = true;
    galat = "";
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const nama = `Displan ${kas.dasar.nama} ${kas.tahun}${bulan ? ` ${namaBulan(bulan)}` : ""}.json`;
      const outputPath = await save({ filters: [{ name: "JSON", extensions: ["json"] }], defaultPath: nama });
      if (!outputPath) return;
      await invoke("export_displan", { anggaranId, bulan: bulan || null, outputPath });
      toast.success("Berkas untuk Displan tersimpan");
      onclose();
    } catch (e) { galat = String(e); }
    finally { sibuk = false; }
  }
</script>

<Modal open judul="Ekspor untuk Displan" {onclose}>
  <p class="info">Hasilnya satu berkas JSON yang Anda unggah sendiri ke Displan. Isinya:</p>
  {#if kas && kredit}
    <dl>
      <dt>{kas.dasar.nama}</dt>
      <dd>
        {#if dpa}
          Total pagu {formatRp(total)}
          <span class="info">{dpa.nomor ? `Nomor ${dpa.nomor}, ` : ""}{dpa.tanggal ? `disahkan ${formatTanggal(dpa.tanggal)}` : "tanggal pengesahan belum diisi"}</span>
        {:else}<span class="lebih">Belum ada tag DPA yang memuat rincian sampai item</span>{/if}
      </dd>
      <dt>Anggaran kas</dt>
      <dd>
        Pagu dan rencana 12 bulan untuk {kas.sub.length} sub kegiatan, {baris.length} rekening
        {#if beda}<span class="lebih">{beda} rekening jumlah 12 bulannya belum sama dengan pagu. <a href="/anggaran/kas">Buka Anggaran Kas</a></span>
        {:else if !kas.sudah_dicatat}<span class="info">Belum dicatat, jadi yang diekspor adalah rencana saat ini</span>{/if}
      </dd>
      <dt><label for="bulan-displan">Realisasi keuangan</label></dt>
      <dd>
        <select id="bulan-displan" class="input" bind:value={bulan} onchange={() => galat = ""}>
          {#each kredit.laporan as l}<option value={l.bulan}>{namaBulan(l.bulan)}</option>{/each}
          <option value={0}>Tanpa realisasi</option>
        </select>
        {#if bulan}<span class="info">{formatRp(realisasi)} di bulan itu, beserta jumlah sejak Januari dan sisa pagunya</span>
        {:else if !kredit.laporan.length}<span class="info">Belum ada laporan realisasi yang diunggah</span>{/if}
      </dd>
    </dl>
    <p class="info">Item belanja dan data pegawai tidak ikut.</p>
  {:else if !galat}<p class="info">Memuat...</p>{/if}
  {#if galat}<p class="lebih" role="alert">{galat}</p>{/if}
  <div class="aksi">
    <button class="btn btn-primary" disabled={sibuk || !dpa || beda > 0} onclick={simpan}>Simpan berkas</button>
    <button class="btn btn-ghost" onclick={onclose}>Batal</button>
  </div>
</Modal>

<style>
  .info { font-size: 12px; color: var(--text-2); }
  .lebih { font-size: 12px; color: var(--danger); overflow-wrap: anywhere; }
  .lebih a { color: var(--accent); }
  dl { display: grid; grid-template-columns: 140px 1fr; margin: 12px 0; font-size: 13px; border-top: 1px solid var(--border); }
  dt, dd { margin: 0; padding: 10px 0; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
  dt { font-weight: 600; }
  dd span { display: block; margin-top: 3px; }
  select { width: auto; min-width: 180px; }
  p[role="alert"] { margin-top: 10px; }
  .aksi { display: flex; gap: 8px; margin-top: 16px; }
</style>
