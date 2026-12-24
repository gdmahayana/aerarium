<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tulisPersen } from "$lib/ancer";
  import { adalahTpp, hitungGaji, isiSetahun, ISIAN_BAWAAN, type IsianGaji } from "$lib/gaji";
  import { tulisAngka } from "$lib/angka";
  import InputRupiah from "$lib/components/InputRupiah.svelte";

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
  let menempel = $state(false);
  let memuat = $state(true);
  let rekening = $state<{ kode: string; uraian: string }[]>([]);
  let isi = $state<IsianGaji>(structuredClone(ISIAN_BAWAAN));
  let terisi = $state<HasilGaji | null>(null);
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
  const kebutuhanTempelan = $derived.by(() => {
    const k = tempelan?.kolom.find(k => /kebutuhan/i.test(k.judul));
    return k && kolom && k !== kolom && k.nilai.every((n, i) => (n === null) === (kolom.nilai[i] === null)) ? k.total : null;
  });

  const hitungan = $derived(rekening.map(r => ({ ...r, ...hitungGaji(r.kode, isi) })));
  const sekarang = $derived(new Map(terisi?.di_luar_tempelan.map(b => [b.kode, b.sekarang])));
  const totalSesudah = $derived(
    hitungan.reduce((n, b) => b.rencana === null ? n : n + b.rencana - (sekarang.get(b.kode) ?? 0), terisi?.total_sekarang ?? 0));
  const ringkas = $derived([false, true].map(tpp => {
    const baris = hitungan.filter(b => adalahTpp(b.kode) === tpp && b.rencana !== null);
    const rencana = baris.reduce((n, b) => n + b.rencana!, 0);
    // Rekening yang hanya diisi rencananya tidak punya kebutuhan untuk dibandingkan
    const lengkap = baris.every(b => b.kebutuhan !== null);
    return { judul: tpp ? "TPP" : "Gaji dan tunjangan", tpp, rencana, kebutuhan: lengkap ? baris.reduce((n, b) => n + b.kebutuhan!, 0) : null };
  }));

  const PENGATURAN: { kunci: Exclude<keyof IsianGaji, "sekali" | "rencana">; label: string }[] = [
    { kunci: "kali_gaji", label: "Gaji dibayar (kali)" },
    { kunci: "kali_iuran", label: "Iuran dibayar (kali)" },
    { kunci: "kali_tpp", label: "TPP dibayar (kali)" },
    { kunci: "cadangan_gaji", label: "Cadangan gaji (%)" },
    { kunci: "cadangan_tpp", label: "Cadangan TPP (%)" },
  ];
  const IURAN: typeof PENGATURAN = [
    { kunci: "tarif_kesehatan", label: "Iuran kesehatan (%)" },
    { kunci: "tarif_kecelakaan", label: "Kecelakaan kerja (%)" },
    { kunci: "tarif_kematian", label: "Kematian (%)" },
    { kunci: "kesehatan_tpp_pns", label: "Iuran kesehatan TPP PNS" },
    { kunci: "kesehatan_tpp_pppk", label: "Iuran kesehatan TPP PPPK" },
  ];

  const tanpaTpp = (kode: string) =>
    kode.startsWith("5.1.01.01.009") && !(kode.endsWith("00001") ? isi.kesehatan_tpp_pns : isi.kesehatan_tpp_pppk);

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
      const [h, t] = await Promise.all([
        invoke<{ rekening: typeof rekening; isi: Partial<IsianGaji> | null }>("get_hitungan_gaji", { anggaranSubKegiatanId: sid }),
        invoke<HasilGaji>("periksa_nominal_gaji", { anggaranSubKegiatanId: sid, nominal: [] }),
      ]);
      if (h.isi) isi = { ...structuredClone(ISIAN_BAWAAN), ...h.isi };
      rekening = h.rekening;
      terisi = t;
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function simpanIsian() {
    try { await invoke("simpan_hitungan_gaji", { anggaranSubKegiatanId: sid, isi }); }
    catch (e) { toast.error(String(e)); }
  }

  async function periksaKetikan() {
    sibuk = true;
    await simpanIsian();
    await periksa();
    sibuk = false;
  }

  function gantiCara(tempel: boolean) {
    menempel = tempel;
    tempelan = null;
    hasil = null;
  }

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

  const nominal = () => !menempel
    ? hitungan.flatMap(b => b.rencana === null ? [] : [{ kode: b.kode, uraian: b.uraian, nominal: b.rencana }])
    : tempelan!.baris.flatMap((b, i) => kolom!.nilai[i] === null ? [] : [{ ...b, nominal: kolom!.nilai[i]! }]);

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
  <h2>Hitung gaji</h2>
  <p>{sub ? `${sub.kode} ${sub.uraian}` : "Susun rencana gaji dan TPP setahun."}</p>
  <p>Alat bantu menghitung. Rincian baru berubah setelah Anda menekan Isi rekening di langkah terakhir.</p>
</div>

{#if !hasil && !tempelan}
  <div class="cara" role="group" aria-label="Cara mengisi">
    <button class="btn btn-ghost" class:dipilih={!menempel} aria-pressed={!menempel} onclick={() => gantiCara(false)}>Ketik</button>
    <button class="btn btn-ghost" class:dipilih={menempel} aria-pressed={menempel} onclick={() => gantiCara(true)}>Tempel dari Excel</button>
  </div>
{/if}

{#if memuat}
  <p class="info">Memuat...</p>
{:else if !menempel && !hasil}
  <!-- Isian tersimpan setiap kali pindah kotak -->
  <div onfocusout={simpanIsian}>
    <div class="card isian">
      <div class="kotak">
        {#each PENGATURAN as p}<label>{p.label}<InputRupiah awalan={p.kunci.startsWith("kesehatan_tpp") ? "Rp" : ""} bind:value={isi[p.kunci]} /></label>{/each}
      </div>
      <details>
        <summary>Tarif iuran</summary>
        <div class="kotak">
          {#each IURAN as p}<label>{p.label}<InputRupiah awalan={p.kunci.startsWith("kesehatan_tpp") ? "Rp" : ""} bind:value={isi[p.kunci]} /></label>{/each}
        </div>
        <p class="info">Iuran kesehatan dihitung dari gaji pokok sampai tunjangan umum, ditambah iuran dari TPP sekali bayar. Iuran kecelakaan kerja dan kematian dihitung dari gaji pokok.</p>
      </details>
      <p class="info">Batas acress gaji 2,5% dari gaji pokok dan tunjangan (Permendagri 17/2026). Cadangan di atas itu tetap bisa dipakai, tetapi perlu dijelaskan sebagai kebutuhan nyata.</p>
    </div>

    <div class="card daftar">
      <table>
        <thead><tr><th>Rekening</th><th class="kanan">Di rincian sekarang</th><th class="isi kanan">Sekali bayar</th><th class="kanan">Kali</th><th class="kanan">Kebutuhan setahun</th><th class="isi kanan">Rencana setahun</th></tr></thead>
        <tbody>
          {#each hitungan as b (b.kode)}
            <tr>
              <td><span class="kode">{b.kode}</span><br />{b.uraian}</td>
              <td class="kanan">{sekarang.has(b.kode) ? formatRp(sekarang.get(b.kode)!) : "-"}</td>
              <td class="isi">
                <InputRupiah aria-label="Sekali bayar {b.uraian}" bind:value={() => isi.sekali[b.kode] ?? "", v => isi.sekali[b.kode] = v} placeholder={b.otomatis === null ? "" : tulisAngka(b.otomatis)} />
                {#if isiSetahun(b.kode)}<span class="kecil">Isi jumlah setahun</span>{:else if b.otomatis !== null && !isi.sekali[b.kode]}<span class="kecil">Dari tarif iuran{tanpaTpp(b.kode) ? ", belum termasuk TPP" : ""}</span>{/if}
              </td>
              <td class="kanan">{b.kali}</td>
              <td class="kanan">{b.kebutuhan === null ? "-" : formatRp(b.kebutuhan)}</td>
              <td class="isi">
                <InputRupiah aria-label="Rencana setahun {b.uraian}" bind:value={() => isi.rencana[b.kode] ?? "", v => isi.rencana[b.kode] = v} placeholder={b.hitungan === null ? "" : tulisAngka(b.hitungan)} />
                {#if isi.rencana[b.kode] && b.hitungan !== null}<span class="kecil">Hitungannya {formatRp(b.hitungan)}</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="info catatan">Rencana setahun terisi sendiri dari hitungan dan dibulatkan ke atas ke ribuan bila memakai cadangan. Ketik di kotaknya untuk memakai angka lain. Rekening yang dibiarkan kosong tidak diubah.</p>

    <div class="aksi bawah">
      <button class="btn btn-primary" disabled={sibuk || hitungan.every(b => b.rencana === null)} onclick={periksaKetikan}>Periksa</button>
      <div class="angka">
        {#each ringkas as r}
          <div>
            <span>{r.judul}</span><b>{formatRp(r.rencana)}</b>
            {#if r.kebutuhan}<span class:lebih={r.rencana < r.kebutuhan}>{r.rencana < r.kebutuhan ? "Kurang" : "Cadangan"} {formatRp(Math.abs(r.rencana - r.kebutuhan))} ({tulisPersen(Math.abs(r.rencana - r.kebutuhan), r.kebutuhan)})</span>{/if}
          </div>
        {/each}
        {#if sub}
          <div><span>Total sub kegiatan</span><b>{formatRp(totalSesudah)}</b><span class:lebih={totalSesudah > sub.pagu + 0.5}>{totalSesudah > sub.pagu + 0.5 ? "Melebihi pagu" : "Sisa pagu"} {formatRp(Math.abs(sub.pagu - totalSesudah))}</span></div>
        {/if}
      </div>
    </div>
  </div>
{:else if menempel && (!tempelan || !kolom)}
  <div class="card isian">
    <p class="info">Di Excel, pilih tabelnya mulai dari judul kolom, termasuk kolom kode rekening, lalu salin dan tempel di bawah. Rincian belum berubah pada langkah ini.</p>
    <textarea class="input" rows="14" aria-label="Tempelan dari Excel" bind:value={teks} placeholder={"Kode rekening\tUraian\tKebutuhan setahun\tRencana\n5.1.01.01.001.00001\tBelanja Gaji Pokok PNS\t1.000.000\t1.100.000"}></textarea>
    <div class="aksi">
      <button class="btn btn-primary" disabled={!teks.trim() || sibuk} onclick={baca}>Periksa</button>
    </div>
  </div>
{:else}
  {#if menempel && tempelan && kolom}
  <div class="card isian">
    <label for="kolom">Kolom yang dipakai sebagai nominal setahun</label>
    <select id="kolom" class="input" bind:value={pilihan} onchange={periksa} disabled={sibuk}>
      {#each tempelan.kolom as k, i}<option value={i}>{k.judul} ({formatRp(k.total)})</option>{/each}
    </select>
    <p class="info">
      {tempelan.baris.length} rekening terbaca.
      {#if kosong}{kosong} di antaranya tanpa nominal di kolom ini, jadi tidak diubah.{/if}
      {#if kebutuhanTempelan}
        Kebutuhan setahun {formatRp(kebutuhanTempelan)}, {kolom.total < kebutuhanTempelan ? "kurang" : "cadangan"} <strong class:lebih={kolom.total < kebutuhanTempelan}>{formatRp(Math.abs(kolom.total - kebutuhanTempelan))} ({tulisPersen(Math.abs(kolom.total - kebutuhanTempelan), kebutuhanTempelan)})</strong>.
      {/if}
    </p>
  </div>
  {/if}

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
              <td>{menempel ? "Tidak ada di tempelan" : "Tidak diisi"}<br /><span class="kecil">Nominalnya dibiarkan</span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  <div class="aksi bawah">
    <button class="btn btn-primary" disabled={sibuk || !berubah} onclick={terapkan}>Isi rekening ({berubah})</button>
    <button class="btn btn-ghost" disabled={sibuk} onclick={() => { tempelan = null; hasil = null; }}>{menempel ? "Ubah tempelan" : "Ubah isian"}</button>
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
  .angka .lebih { color: var(--danger); }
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
  .cara { display: flex; gap: 6px; margin-bottom: 12px; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .kotak { display: grid; grid-template-columns: repeat(5, 1fr); align-items: end; gap: 12px; }
  .kotak label { margin: 0; font-size: 12px; }
  summary { margin: 14px 0 10px; font-size: 13px; color: var(--text-2); cursor: pointer; }
  details { margin-bottom: 10px; }
  details .info { margin-top: 10px; }
  .catatan { margin-top: 10px; }
  .isi { width: 170px; }
  .isi :global(input) { text-align: right; font-variant-numeric: tabular-nums; }
  /* Placeholder di sini angka hasil hitungan, jadi harus terbaca */
  .isi :global(input::placeholder) { color: var(--text-2); opacity: 1; }
  .isi .kecil { display: block; margin-top: 3px; text-align: right; color: var(--text-2); }
  .bawah .angka { padding: 0; margin: 0; gap: 28px; }
  .bawah .angka > div { white-space: nowrap; }
</style>
