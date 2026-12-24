<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tulisPersen } from "$lib/ancer";

  interface Kolom { judul: string; total: number; nilai: (number | null)[]; }
  interface Tempelan { baris: { kode: string; uraian: string }[]; kolom: Kolom[]; }
  interface BarisGaji {
    kode: string; uraian: string; sekarang: number; baru: number;
    tindakan: "ubah" | "tambah" | "sama" | "lewati"; catatan: string | null;
  }
  interface HasilGaji {
    uji_coba: string | null; baris: BarisGaji[]; di_luar_tempelan: BarisGaji[];
    total_sekarang: number; total_sesudah: number;
  }

  const sid = $derived(Number($page.params.sid));
  const LABEL = { ubah: "Diubah", tambah: "Ditambah", sama: "Sama", lewati: "Dilewati" };

  let sub = $state<{ kode: string; uraian: string; pagu: number } | null>(null);
  let teks = $state("");
  let tempelan = $state<Tempelan | null>(null);
  let pilihan = $state(0);
  let hasil = $state<HasilGaji | null>(null);
  let sibuk = $state(false);

  const kolom = $derived(tempelan?.kolom[pilihan] ?? null);
  const kosong = $derived(kolom?.nilai.filter(n => n === null).length ?? 0);
  const berubah = $derived(hasil?.baris.filter(b => b.tindakan === "ubah" || b.tindakan === "tambah").length ?? 0);
  const dilewati = $derived(hasil?.baris.filter(b => b.tindakan === "lewati").length ?? 0);
  // Cadangan hanya bisa dihitung bila kebutuhannya ikut ditempel dan terisi di baris yang sama
  const kebutuhan = $derived.by(() => {
    const k = tempelan?.kolom.find(k => /kebutuhan/i.test(k.judul));
    return k && kolom && k !== kolom && k.nilai.every((n, i) => (n === null) === (kolom.nilai[i] === null)) ? k.total : null;
  });

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0 }).format(n);
  }

  onMount(async () => {
    try {
      const tahun = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!tahun) return;
      const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: tahun.id });
      const [daftar, ask] = await Promise.all([
        invoke<{ anggaran_sub_kegiatan_id: number; kode: string; uraian: string }[]>("get_ringkasan_sub_kegiatan", { anggaranId: id }),
        invoke<{ id: number; pagu: number }[]>("get_anggaran_sub_kegiatan", { anggaranId: id }),
      ]);
      const nama = daftar.find(r => r.anggaran_sub_kegiatan_id === sid);
      if (nama) sub = { kode: nama.kode, uraian: nama.uraian, pagu: ask.find(a => a.id === sid)?.pagu ?? 0 };
    } catch (e) { toast.error(String(e)); }
  });

  async function baca() {
    sibuk = true;
    try {
      const t = await invoke<Tempelan>("baca_tempelan_gaji", { teks });
      // Kolom selisih bisa berisi minus dan tidak mungkin menjadi nominal rincian
      t.kolom = t.kolom.filter(k => k.nilai.every(n => n === null || n >= 0));
      if (!t.kolom.length) throw "Tidak ada kolom nominal yang bisa dipakai di tempelan";
      const rencana = t.kolom.findIndex(k => /^rencana/i.test(k.judul));
      tempelan = t;
      pilihan = rencana >= 0 ? rencana : t.kolom.reduce((a, k, i) => k.total > t.kolom[a].total ? i : a, 0);
      await periksa();
    } catch (e) { tempelan = null; toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const nominal = () =>
    tempelan!.baris.flatMap((b, i) => kolom!.nilai[i] === null ? [] : [{ ...b, nominal: kolom!.nilai[i]! }]);

  async function periksa() {
    hasil = null;
    const dipilih = pilihan;
    try {
      const h = await invoke<HasilGaji>("periksa_nominal_gaji", { anggaranSubKegiatanId: sid, nominal: nominal() });
      if (dipilih === pilihan) hasil = h;
    } catch (e) { toast.error(String(e)); }
  }

  async function terapkan() {
    sibuk = true;
    try {
      await invoke("terapkan_nominal_gaji", { anggaranSubKegiatanId: sid, nominal: nominal() });
      toast.success(`${berubah} rekening diisi. Isi sebelumnya tersimpan di Rekam & Uji Coba.`);
      await goto(`/anggaran/sub/${sid}`);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }
</script>

<div class="page-header">
  <a href="/anggaran/sub/{sid}" style="font-size:12px; color:var(--text-2);">← Rincian sub kegiatan</a>
  <h2>Tempel nominal gaji</h2>
  <p>{sub ? `${sub.kode} ${sub.uraian}` : "Isi rincian gaji dan TPP dari tabel Excel."}</p>
</div>

{#if !tempelan || !kolom}
  <div class="card isian">
    <p class="info">Di Excel, pilih tabelnya mulai dari judul kolom, termasuk kolom kode rekening, lalu salin dan tempel di bawah. Rincian belum berubah pada langkah ini.</p>
    <textarea class="input" rows="14" aria-label="Tempelan dari Excel" bind:value={teks} placeholder={"Kode rekening\tUraian\tKebutuhan setahun\tRencana\n5.1.01.01.001.00001\tBelanja Gaji Pokok PNS\t1.000.000\t1.100.000"}></textarea>
    <div class="aksi">
      <button class="btn btn-primary" disabled={!teks.trim() || sibuk} onclick={baca}>Periksa</button>
    </div>
  </div>
{:else}
  <div class="card isian">
    <label for="kolom">Kolom yang dipakai sebagai nominal setahun</label>
    <select id="kolom" class="input" bind:value={pilihan} onchange={periksa} disabled={sibuk}>
      {#each tempelan.kolom as k, i}<option value={i}>{k.judul} ({formatRp(k.total)})</option>{/each}
    </select>
    <p class="info">
      {tempelan.baris.length} rekening terbaca.
      {#if kosong}{kosong} di antaranya tanpa nominal di kolom ini, jadi tidak diubah.{/if}
      {#if kebutuhan}
        Kebutuhan setahun {formatRp(kebutuhan)}, {kolom.total < kebutuhan ? "kurang" : "cadangan"} <strong class:lebih={kolom.total < kebutuhan}>{formatRp(Math.abs(kolom.total - kebutuhan))} ({tulisPersen(Math.abs(kolom.total - kebutuhan), kebutuhan)})</strong>.
      {/if}
    </p>
  </div>

  {#if hasil}
    <div class="card angka">
      <div><span>Total rincian sekarang</span><b>{formatRp(hasil.total_sekarang)}</b></div>
      <div><span>Total sesudah diisi</span><b>{formatRp(hasil.total_sesudah)}</b></div>
      {#if sub}
        <div>
          <span>{hasil.total_sesudah > sub.pagu ? "Melebihi pagu" : "Sisa pagu"}</span>
          <b class:lebih={hasil.total_sesudah > sub.pagu}>{formatRp(Math.abs(sub.pagu - hasil.total_sesudah))}</b>
        </div>
      {/if}
    </div>

    {#if dilewati}<p class="info lebih">{dilewati} rekening dilewati. Alasannya tertulis di barisnya.</p>{/if}

    <div class="card daftar">
      <table>
        <thead><tr><th>Rekening</th><th class="kanan">Sekarang</th><th class="kanan">Menjadi</th><th>Keterangan</th></tr></thead>
        <tbody>
          {#each hasil.baris as b (b.kode)}
            <tr class:redup={b.tindakan === "sama"}>
              <td><span class="kode">{b.kode}</span><br />{b.uraian}</td>
              <td class="kanan">{formatRp(b.sekarang)}</td>
              <td class="kanan">{formatRp(b.tindakan === "lewati" ? b.sekarang : b.baru)}</td>
              <td class:lebih={b.tindakan === "lewati"}>{LABEL[b.tindakan]}{#if b.catatan}<br /><span class="kecil">{b.catatan}</span>{/if}</td>
            </tr>
          {/each}
          {#each hasil.di_luar_tempelan as b (b.kode)}
            <tr>
              <td><span class="kode">{b.kode}</span><br />{b.uraian}</td>
              <td class="kanan">{formatRp(b.sekarang)}</td>
              <td class="kanan">{formatRp(b.sekarang)}</td>
              <td>Tidak ada di tempelan<br /><span class="kecil">Nominalnya dibiarkan</span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  <div class="aksi bawah">
    <button class="btn btn-primary" disabled={sibuk || !berubah} onclick={terapkan}>Isi {berubah} rekening</button>
    <button class="btn btn-ghost" disabled={sibuk} onclick={() => { tempelan = null; hasil = null; }}>Ubah tempelan</button>
    {#if hasil}<span class="info">Mengisi {hasil.uji_coba ? `uji coba "${hasil.uji_coba}"` : "anggaran utama"}. Isi sebelumnya direkam lebih dulu.</span>{/if}
  </div>
{/if}

<style>
  .isian { padding: 16px; margin-bottom: 12px; }
  .isian label { display: block; margin-bottom: 6px; font-size: 13px; color: var(--text-2); }
  .info { font-size: 13px; color: var(--text-2); }
  .isian textarea { margin-top: 10px; font-family: monospace; font-size: 12px; resize: vertical; white-space: pre; }
  .isian select + .info { margin-top: 10px; }
  .aksi { display: flex; align-items: center; gap: 10px; margin-top: 12px; }
  /* Menutup jarak bawah <main>, supaya tabel tidak tampak di bawah tombol */
  .bawah { position: sticky; bottom: -32px; padding: 12px 0; background: var(--bg); }
  .angka { display: flex; gap: 40px; padding: 14px 16px; margin-bottom: 12px; font-variant-numeric: tabular-nums; }
  .angka span { display: block; font-size: 12px; color: var(--text-2); }
  .angka b { font-size: 15px; }
  .daftar { padding: 0; margin-top: 12px; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); }
  tr:last-child td { border-bottom: none; }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .kecil { font-size: 12px; }
  .redup { color: var(--text-2); }
  .lebih { color: var(--danger); }
</style>
