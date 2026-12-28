<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tulisPersen } from "$lib/ancer";
  import { tulisAngka } from "$lib/angka";
  import {
    adaIsian, adalahTpp, bacaIsian, bulanThr, daftarPeriode, hitungGaji, hitunganPeriode, hitungKecukupan, ISIAN_BAWAAN, jagaKredit,
    peringatanKecukupan, PILIHAN_BULAN, rencanaPeriode, SKENARIO, teruskan, usulanThr, type IsianGaji,
  } from "$lib/gaji";
  import { isiRealisasiGaji, namaBulan as namaBulanKe, type DaftarKredit } from "$lib/kredit";
  import { salin } from "$lib/salin";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import Modal from "$lib/components/Modal.svelte";

  interface Kolom { judul: string; total: number; nilai: (number | null)[]; }
  interface Tempelan { baris: { kode: string; uraian: string }[]; kolom: Kolom[]; }
  interface Sub { id: number; kode: string; uraian: string; pagu: number; }
  interface BarisGaji {
    kode: string; uraian: string; sekarang: number; baru: number;
    tindakan: "ubah" | "tambah" | "sama" | "lewati"; catatan: string | null;
  }
  interface HasilGaji {
    uji_coba: string | null; baris: BarisGaji[]; di_luar_tempelan: BarisGaji[];
    total_sekarang: number; total_sesudah: number;
  }

  type Teks = Exclude<{ [K in keyof IsianGaji]: IsianGaji[K] extends string ? K : never }[keyof IsianGaji], undefined>;
  const PERSEN: { kunci: Teks; label: string }[] = [
    { kunci: "thr_gaji", label: "THR, bagian gaji (%)" },
    { kunci: "thr_tpp", label: "THR, bagian TPP (%)" },
    { kunci: "g13_gaji", label: "Gaji ke-13, bagian gaji (%)" },
    { kunci: "g13_tpp", label: "Gaji ke-13, bagian TPP (%)" },
    { kunci: "cadangan_gaji", label: "Cadangan gaji (%)" },
    { kunci: "cadangan_tpp", label: "Cadangan TPP (%)" },
  ];
  const IURAN: { kunci: Teks; label: string; rupiah?: true }[] = [
    { kunci: "tarif_kesehatan", label: "Iuran kesehatan (%)" },
    { kunci: "tarif_kecelakaan", label: "Kecelakaan kerja (%)" },
    { kunci: "tarif_kematian", label: "Kematian (%)" },
    { kunci: "kesehatan_tpp_pns", label: "Iuran kesehatan TPP PNS", rupiah: true },
    { kunci: "kesehatan_tpp_pppk", label: "Iuran kesehatan TPP PPPK", rupiah: true },
  ];
  const LABEL = { ubah: "Diubah", tambah: "Ditambah", sama: "Sama", lewati: "Dilewati" };
  const TAB = [["rencana", "Rencana setahun"], ["bulan", "Rencana per bulan"], ["realisasi", "Realisasi"], ["cukup", "Cukup berapa bulan"], ["jaga", "Penjagaan kredit"]] as const;

  let tab = $state<(typeof TAB)[number][0]>($page.url.searchParams.get("tab") === "cukup" ? "cukup" : "rencana");
  let memuat = $state(true);
  let anggaranId = $state<number | null>(null);
  /** Semua rekening gaji di Master Data, termasuk yang tidak dipakai di anggaran ini */
  let semuaRekening: { kode: string; uraian: string; dipakai: boolean }[] = [];
  /** Yang ditampilkan: rekening di rincian, dan rekening lain yang sudah punya isian */
  let rekening = $state<typeof semuaRekening>([]);
  let daftarSub = $state<Sub[]>([]);
  let subId = $state<number | null>(null);
  /** Sub kegiatan yang membuka halaman ini, untuk tautan kembali */
  let dariSub = $state<Sub | null>(null);
  let isi = $state<IsianGaji>(structuredClone(ISIAN_BAWAAN));
  let terisi = $state<HasilGaji | null>(null);
  let hasil = $state<HasilGaji | null>(null);
  let sibuk = $state(false);
  let fokus = $state<{ kode: string; periode: string } | null>(null);

  let menempel = $state(false);
  let teks = $state("");
  let tujuan = $state("sekali");
  let tempelan = $state<Tempelan | null>(null);
  let pilihan = $state(0);

  const sub = $derived(daftarSub.find(s => s.id === subId) ?? null);
  const periode = $derived(daftarPeriode(isi));
  const usulan = $derived(usulanThr(isi.tahun));
  const namaBulan = (id: string) => PILIHAN_BULAN.find(b => b.id === id)?.nama;
  const hitungan = $derived(rekening.map(r => ({ ...r, ...hitungGaji(r.kode, isi) })));
  const pagu = $derived(new Map(terisi?.di_luar_tempelan.map(b => [b.kode, b.sekarang])));
  const totalSesudah = $derived(
    hitungan.reduce((n, b) => b.rencana === null ? n : n + b.rencana - (pagu.get(b.kode) ?? 0), terisi?.total_sekarang ?? 0));
  const ringkas = $derived([false, true].map(tpp => {
    const baris = hitungan.filter(b => adalahTpp(b.kode) === tpp && b.rencana !== null);
    // Rekening yang hanya diisi rencananya tidak punya kebutuhan untuk dibandingkan
    const lengkap = baris.every(b => b.kebutuhan !== null);
    return {
      judul: tpp ? "TPP" : "Gaji dan tunjangan",
      rencana: baris.reduce((n, b) => n + b.rencana!, 0),
      kebutuhan: lengkap ? baris.reduce((n, b) => n + b.kebutuhan!, 0) : null,
    };
  }));
  const penjagaan = $derived(hitungan
    .filter(b => pagu.has(b.kode) || b.kebutuhan !== null || Object.values(isi.realisasi[b.kode] ?? {}).some(Boolean))
    .map(b => {
      const nilai = pagu.get(b.kode) ?? 0;
      // Tanpa rencana, sisa kebutuhannya tidak diketahui sehingga tidak boleh disebut cukup
      return { ...b, pagu: nilai, tanpaRencana: b.kebutuhan === null, ...jagaKredit(b.kode, nilai, isi) };
    }));
  const jumlahJaga = $derived([false, true].map(tpp => {
    const b = penjagaan.filter(x => adalahTpp(x.kode) === tpp);
    const n = (f: (x: (typeof b)[number]) => number) => b.reduce((t, x) => t + f(x), 0);
    return { judul: tpp ? "TPP" : "Gaji dan tunjangan", pagu: n(x => x.pagu), realisasi: n(x => x.realisasi), sisa: n(x => x.sisa_kebutuhan), selisih: n(x => x.selisih) };
  }));
  const kecukupan = $derived(hitungKecukupan(rekening.map(r => ({ kode: r.kode, pagu: pagu.get(r.kode) ?? 0 })), isi));
  const tidakCukup = $derived(subId === null ? [] : kecukupan.filter(k => k.habis));
  const jumlahTambahan = $derived(SKENARIO.map((_, i) => kecukupan.reduce((n, k) => n + Math.max(0, k.tambahan[i]), 0)));
  const kurang = $derived(penjagaan.filter(b => b.selisih < -0.5));
  const tanpaRencana = $derived(penjagaan.filter(b => b.tanpaRencana).length);
  const berubah = $derived(hasil?.baris.filter(b => b.tindakan === "ubah" || b.tindakan === "tambah").length ?? 0);
  const dilewati = $derived(hasil?.baris.filter(b => b.tindakan === "lewati").length ?? 0);
  const bisaDiteruskan = $derived(
    tab === "bulan" && fokus && /^\d+$/.test(fokus.periode) && fokus.periode !== "12" && isi.bulan[fokus.kode]?.[fokus.periode] ? fokus : null);

  const tanpaTpp = (kode: string) =>
    kode.startsWith("5.1.01.01.009") && !(kode.endsWith("00001") ? isi.kesehatan_tpp_pns : isi.kesehatan_tpp_pppk);
  const namaPeriode = (id: string) => periode.find(p => p.id === id)?.nama ?? "";
  const namaRekening = (kode: string) => rekening.find(r => r.kode === kode)?.uraian ?? kode;

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0, maximumFractionDigits: 0 }).format(n);
  }

  function setSel(jenis: "bulan" | "realisasi", kode: string, p: string, v: string) {
    isi[jenis][kode] ??= {};
    if (v) isi[jenis][kode][p] = v;
    else delete isi[jenis][kode][p];
  }

  /** Nominal yang dihitung di satu sel tabel per bulan */
  const nilaiSel = (kode: string, p: string) =>
    tab === "realisasi" && isi.realisasi[kode]?.[p] ? Number(isi.realisasi[kode][p]) : tab === "realisasi" ? 0 : rencanaPeriode(kode, p, isi) ?? 0;

  onMount(async () => {
    try {
      const tahun = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!tahun) return;
      const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: tahun.id });
      const h = await invoke<{ rekening: typeof semuaRekening; sub: Sub[]; isi: Record<string, unknown> | null }>("get_hitungan_gaji", { anggaranId: id });
      isi = bacaIsian(h.isi, tahun.tahun);
      semuaRekening = h.rekening;
      tampilkanTerisi();
      daftarSub = h.sub;
      const asal = Number($page.url.searchParams.get("sub"));
      dariSub = h.sub.find(s => s.id === asal) ?? null;
      subId = (dariSub ?? h.sub[0])?.id ?? null;
      await muatPagu();
      anggaranId = id;
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muatPagu() {
    terisi = subId === null ? null : await invoke<HasilGaji>("periksa_nominal_gaji", { anggaranSubKegiatanId: subId, nominal: [] });
  }

  /** Hanya menambah baris, supaya baris yang isinya sedang dihapus tidak hilang saat diketik */
  function tampilkanTerisi() {
    const tampil = new Set(rekening.map(r => r.kode));
    rekening = semuaRekening.filter(r => r.dipakai || tampil.has(r.kode) || adaIsian(r.kode, isi));
  }

  async function simpan() {
    if (anggaranId === null) return;
    tampilkanTerisi();
    try { await invoke("simpan_hitungan_gaji", { anggaranId, isi }); }
    catch (e) { toast.error(String(e)); }
  }

  function lanjutkan() {
    if (!bisaDiteruskan) return;
    teruskan(bisaDiteruskan.kode, bisaDiteruskan.periode, isi);
    simpan();
  }

  const nominal = () => hitungan.flatMap(b => b.rencana === null ? [] : [{ kode: b.kode, uraian: b.uraian, nominal: b.rencana }]);

  async function periksa() {
    sibuk = true;
    await simpan();
    try { hasil = await invoke<HasilGaji>("periksa_nominal_gaji", { anggaranSubKegiatanId: subId, nominal: nominal() }); }
    catch (e) { toast.error(String(e)); }
    sibuk = false;
  }

  async function terapkan() {
    sibuk = true;
    try {
      await invoke("terapkan_nominal_gaji", { anggaranSubKegiatanId: subId, nominal: nominal() });
      toast.success(`${berubah} rekening diisi. Isi sebelumnya tersimpan di Rekam & Uji Coba.`);
      await goto(`/anggaran/sub/${subId}`);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  /** Isi yang sudah ada untuk bulan yang laporannya tersimpan diganti menurut laporan itu */
  async function ambilLaporan() {
    sibuk = true;
    try {
      const bulan = isiRealisasiGaji(isi, await invoke<DaftarKredit>("get_kredit", { anggaranId }));
      if (!bulan.length) throw "Belum ada laporan yang memuat rekening gaji. Unggah dulu di Realisasi Keuangan.";
      await simpan();
      toast.success(`Realisasi ${bulan.map(namaBulanKe).join(", ")} diisi dari laporan SIPD.`);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  function salinKecukupan() {
    const angka = (n: number) => String(Math.round(n));
    salin([
      ["Kelompok", "Sebulan", "Pagu", "Cukup untuk (kali bayar)", ...SKENARIO.map(s => `Tambahan untuk ${s.label}`)],
      ...kecukupan.map(k => [k.judul, angka(k.sebulan), angka(k.pagu), String(k.kali), ...k.tambahan.map(n => angka(Math.max(0, n)))]),
      ["Jumlah tambahan", "", "", "", ...jumlahTambahan.map(angka)],
    ].map(b => b.join("\t")).join("\n"), "Tabel");
  }

  function bukaTempel() {
    tempelan = null;
    teks = "";
    // Biasanya yang ditempel adalah periode berikutnya yang realisasinya belum ada
    const kosong = periode.find(p => !rekening.some(r => isi.realisasi[r.kode]?.[p.id]));
    tujuan = tab === "realisasi" ? `nyata-${kosong?.id ?? "12"}` : "sekali";
    menempel = true;
  }

  async function bacaTempelan() {
    sibuk = true;
    try {
      const t = await invoke<Tempelan>("baca_tempelan_gaji", { teks });
      t.kolom = t.kolom.filter(k => k.nilai.every(n => n === null || n >= 0));
      if (!t.kolom.length) throw "Tidak ada kolom nominal yang bisa dipakai di tempelan";
      const pola = tujuan === "sekali" ? /sekali/i : tujuan === "rencana" ? /^rencana/i : /bulan ini/i;
      pilihan = Math.max(0, t.kolom.findIndex(k => pola.test(k.judul)));
      tempelan = t;
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  async function pakaiTempelan() {
    const dikenal = new Set(semuaRekening.map(r => r.kode));
    let masuk = 0;
    tempelan!.baris.forEach((b, i) => {
      const n = tempelan!.kolom[pilihan].nilai[i];
      if (n === null || !dikenal.has(b.kode)) return;
      if (tujuan === "sekali" || tujuan === "rencana") isi[tujuan][b.kode] = String(n);
      else setSel("realisasi", b.kode, tujuan.slice(6), String(n));
      masuk++;
    });
    menempel = false;
    await simpan();
    const lewat = tempelan!.baris.length - masuk;
    toast.success(`${masuk} rekening terisi.${lewat ? ` ${lewat} dilewati karena tanpa nominal atau kodenya tidak ada di Master Data.` : ""}`);
  }
</script>

<div class="page-header">
  {#if dariSub}<div><a href="/anggaran/sub/{dariSub.id}" style="font-size:12px; color:var(--text-2);">← {dariSub.uraian}</a></div>{/if}
  <h2>Gaji & TPP</h2>
</div>

{#if memuat}
  <p class="info">Memuat...</p>
{:else if anggaranId === null}
  <div class="card kosong"><p class="info">Belum ada tahun anggaran aktif.</p><a class="btn btn-primary" href="/tahun-anggaran">Buat tahun anggaran</a></div>
{:else if hasil}
  <div class="card angka">
    <div><span>Total rincian sekarang</span><b>{formatRp(hasil.total_sekarang)}</b></div>
    <div><span>Total sesudah diisi</span><b>{formatRp(hasil.total_sesudah)}</b></div>
    {#if sub}
      <div>
        <span>{hasil.total_sesudah > sub.pagu + 0.5 ? "Melebihi pagu" : "Sisa pagu"}</span>
        <b class:lebih={hasil.total_sesudah > sub.pagu + 0.5}>{formatRp(Math.abs(sub.pagu - hasil.total_sesudah))}</b>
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
            <td>{b.uraian}<br /><span class="kode">{b.kode}</span></td>
            <td class="kanan">{formatRp(b.sekarang)}</td>
            <td class="kanan">{formatRp(b.tindakan === "lewati" ? b.sekarang : b.baru)}</td>
            <td class:lebih={b.tindakan === "lewati"}>{LABEL[b.tindakan]}{#if b.catatan}<br /><span class="kecil">{b.catatan}</span>{/if}</td>
          </tr>
        {/each}
        {#each hasil.di_luar_tempelan as b (b.kode)}
          <tr>
            <td>{b.uraian}<br /><span class="kode">{b.kode}</span></td>
            <td class="kanan">{formatRp(b.sekarang)}</td>
            <td class="kanan">{formatRp(b.sekarang)}</td>
            <td>Tidak diisi<br /><span class="kecil">Nominalnya dibiarkan</span></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="aksi bawah">
    <button class="btn btn-primary" disabled={sibuk || !berubah} onclick={terapkan}>Isi rekening ({berubah})</button>
    <button class="btn btn-ghost" disabled={sibuk} onclick={() => hasil = null}>Kembali</button>
    <span class="info">Mengisi {sub?.uraian} di {hasil.uji_coba ? `uji coba "${hasil.uji_coba}"` : "anggaran utama"}. Isi sebelumnya direkam lebih dulu.</span>
  </div>
{:else}
  <div class="cara">
    {#each TAB as [id, label]}
      <button class="btn btn-ghost" class:dipilih={tab === id} aria-pressed={tab === id} onclick={() => { tab = id; fokus = null; }}>{label}</button>
    {/each}
    {#if daftarSub.length > 1}
      <select class="input pilih-sub" aria-label="Sub kegiatan gaji" bind:value={subId} onchange={() => muatPagu().catch(e => toast.error(String(e)))}>
        {#each daftarSub as s}<option value={s.id}>{s.kode} {s.uraian}</option>{/each}
      </select>
    {/if}
    {#if tab === "rencana" || tab === "realisasi"}
      <div class="aksi tempel">
        {#if tab === "realisasi"}<button class="btn btn-ghost" disabled={sibuk} onclick={ambilLaporan}>Ambil dari laporan SIPD</button>{/if}
        <button class="btn btn-ghost" onclick={bukaTempel}>Tempel dari Excel</button>
      </div>
    {/if}
  </div>

  <!-- Isian tersimpan setiap kali pindah kotak -->
  <div onfocusout={simpan}>
    {#if tab === "rencana"}
      {#if tidakCukup.length}
        <p class="info jarak">
          <strong class="lebih">{tidakCukup.map(peringatanKecukupan).join(" ")}</strong>
          <button class="tautan" onclick={() => tab = "cukup"}>Lihat tambahan yang diperlukan</button>
        </p>
      {/if}
      <details class="card isian" open>
        <summary>Setelan THR, gaji ke-13, dan cadangan</summary>
        <div class="kotak">
          {#each PERSEN as p}<label>{p.label}<InputRupiah awalan="" bind:value={isi[p.kunci]} /></label>{/each}
          <label>THR dibayar<select class="input" bind:value={isi.thr_bulan}><option value="auto">{usulan ? `Otomatis (${namaBulan(usulan.bulan)})` : "Belum dipilih (Maret)"}</option>{#each PILIHAN_BULAN as b}<option value={b.id}>{b.nama}</option>{/each}</select></label>
          <label>Gaji ke-13 dibayar<select class="input" bind:value={isi.g13_bulan}>{#each PILIHAN_BULAN as b}<option value={b.id}>{b.nama}</option>{/each}</select></label>
        </div>
        <p class="info thr">
          {#if usulan}
            Idul Fitri {isi.tahun} {usulan.perkiraan ? "diperkirakan" : "ditetapkan"} {usulan.idul_fitri.toLocaleDateString("id-ID", { day: "numeric", month: "long" })}. THR paling cepat dibayar 10 hari kerja sebelumnya, jadi bulan yang diusulkan {namaBulan(usulan.bulan)}. Pilih bulan lain kalau dibayar di bulan lain.
          {:else}
            Tanggal Idul Fitri {isi.tahun} belum ada di aplikasi, jadi pilih sendiri bulan THR.
          {/if}
        </p>
        <details>
          <summary>Tarif iuran</summary>
          <div class="kotak">
            {#each IURAN as p}<label>{p.label}<InputRupiah awalan={p.rupiah ? "Rp" : ""} bind:value={isi[p.kunci]} /></label>{/each}
          </div>
          <p class="info">Iuran kesehatan dihitung dari gaji pokok sampai tunjangan umum, ditambah iuran dari TPP sebulan. Iuran kecelakaan kerja dan kematian dihitung dari gaji pokok. Iuran tidak dibayar di THR dan gaji ke-13.</p>
        </details>
        <p class="info">Batas acress gaji 2,5% dari gaji pokok dan tunjangan (Permendagri 17/2026). Cadangan di atas itu tetap bisa dipakai, tetapi perlu dijelaskan sebagai kebutuhan nyata.</p>
      </details>

      <div class="card daftar">
        <table>
          <thead><tr><th>Rekening</th><th class="kanan">Di rincian sekarang</th><th class="isi kanan">Sekali bayar</th><th class="kanan">Kebutuhan setahun</th><th class="isi kanan">Rencana setahun</th></tr></thead>
          <tbody>
            {#each hitungan as b (b.kode)}
              <tr>
                <td>{b.uraian}<br /><span class="kode">{b.kode}</span></td>
                <td class="kanan">{pagu.has(b.kode) ? formatRp(pagu.get(b.kode)!) : "-"}</td>
                <td class="isi">
                  <InputRupiah aria-label="Sekali bayar {b.uraian}" bind:value={() => isi.sekali[b.kode] ?? "", v => isi.sekali[b.kode] = v} placeholder={b.otomatis === null ? "" : tulisAngka(b.otomatis)} />
                  {#if b.otomatis !== null}<span class="kecil">Dari tarif iuran{tanpaTpp(b.kode) ? ", belum termasuk TPP" : ""}</span>{/if}
                </td>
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
      <p class="info catatan">Sekali bayar dipakai untuk tiap bulan, THR, dan gaji ke-13. Bulan yang berbeda diubah di Rencana per bulan. Rencana setahun dibulatkan ke atas ke ribuan bila memakai cadangan. Rekening yang dibiarkan kosong tidak diubah. Yang tampil hanya rekening di rincian belanja, ditambah rekening lain yang sudah Anda isi.</p>
    {:else if tab === "bulan" || tab === "realisasi"}
      {@const jenis = tab}
      <p class="info jarak">
        {#if jenis === "bulan"}
          Angka abu-abu berasal dari sekali bayar dan tarif iuran. Ketik di bulan yang berbeda, misalnya saat ada kenaikan berkala atau pegawai pensiun.
        {:else}
          Angka abu-abu adalah rencana yang belum dibayar. Ketik realisasinya, dan isi 0 bila memang tidak dibayar. Kalau realisasi satu bulan sudah memuat THR atau gaji ke-13, isi kolom THR atau gaji ke-13 dengan 0.
        {/if}
      </p>
      {#key jenis}
      <div class="card gulir">
        <table class="matriks">
          <thead><tr><th class="tetap">Rekening</th>{#each periode as p}<th class="kanan">{p.nama}</th>{/each}<th class="kanan">Jumlah</th></tr></thead>
          <tbody>
            {#each rekening as r (r.kode)}
              <tr>
                <td class="tetap">{r.uraian}<br /><span class="kode">{r.kode}</span></td>
                {#each periode as p (p.id)}
                  {@const acuan = jenis === "bulan" ? hitunganPeriode(r.kode, p.id, isi) : rencanaPeriode(r.kode, p.id, isi)}
                  <td>
                    <InputRupiah awalan="" aria-label="{jenis === 'bulan' ? 'Rencana' : 'Realisasi'} {p.nama} {r.uraian}" placeholder={acuan === null ? "" : tulisAngka(acuan)}
                      onfocus={() => fokus = { kode: r.kode, periode: p.id }}
                      bind:value={() => isi[jenis][r.kode]?.[p.id] ?? "", v => setSel(jenis, r.kode, p.id, v)} />
                  </td>
                {/each}
                <td class="kanan jumlah">{formatRp(periode.reduce((n, p) => n + nilaiSel(r.kode, p.id), 0))}</td>
              </tr>
            {/each}
          </tbody>
          <tfoot>
            <tr>
              <td class="tetap">Jumlah</td>
              {#each periode as p (p.id)}<td class="kanan">{formatRp(rekening.reduce((n, r) => n + nilaiSel(r.kode, p.id), 0))}</td>{/each}
              <td class="kanan">{formatRp(rekening.reduce((n, r) => n + periode.reduce((m, p) => m + nilaiSel(r.kode, p.id), 0), 0))}</td>
            </tr>
          </tfoot>
        </table>
      </div>
      {/key}
    {:else if tab === "cukup"}
      {#if !kecukupan.length || subId === null}
        <div class="card kosong"><p class="info">{subId === null ? "Belum ada sub kegiatan gaji di tahun ini, jadi pagunya belum bisa dibandingkan." : "Belum ada rencana gaji atau TPP. Isi sekali bayar di Rencana setahun dulu."}</p></div>
      {:else}
        <div class="card daftar cukup">
          <table>
            <thead><tr><th>Kelompok</th><th class="kanan">Sebulan</th><th class="kanan">Pagu</th><th>Cukup untuk</th>{#each SKENARIO as s}<th class="kanan">Tambahan untuk {s.label}</th>{/each}</tr></thead>
            <tbody>
              {#each kecukupan as k (k.judul)}
                <tr>
                  <td><span class="satu-baris">{k.judul}</span>{#if k.tanpa_rencana}<br /><span class="kecil redup">{k.tanpa_rencana} rekening tanpa rencana tidak dihitung</span>{/if}</td>
                  <td class="kanan">{formatRp(k.sebulan)}</td>
                  <td class="kanan">{formatRp(k.pagu)}</td>
                  <td><b class="satu-baris" class:lebih={k.habis}>{k.kali} dari {k.rencana_kali} kali bayar</b><br /><span class="kecil redup">{k.habis ? `${k.sampai ? `Sampai ${k.sampai}, k` : "K"}urang mulai ${k.habis}` : "Cukup setahun"}</span></td>
                  {#each k.tambahan as n}
                    <td class="kanan">{#if n > 0.5}<b class="lebih">{formatRp(n)}</b>{:else}Cukup<br /><span class="kecil redup">Lebih {formatRp(Math.abs(n))}</span>{/if}</td>
                  {/each}
                </tr>
              {/each}
              <tr><td colspan="4"><b>Jumlah tambahan</b></td>{#each jumlahTambahan as n}<td class="kanan"><b>{formatRp(n)}</b></td>{/each}</tr>
            </tbody>
          </table>
        </div>
        <div class="aksi jarak"><button class="btn btn-ghost" onclick={salinKecukupan}>Salin untuk Excel</button></div>
        <p class="info catatan">
          14 kali bayar berarti 12 bulan ditambah THR ({namaBulan(bulanThr(isi))}) dan gaji ke-13 ({namaBulan(isi.g13_bulan)}). Bulan habisnya pagu mengikuti urutan bayar itu. Kalau keduanya tidak dibayar, isi 0 di setelan Rencana setahun.
          Yang sudah dibayar memakai realisasinya. Cadangan tidak termasuk, dan lebih di satu kelompok tidak mengurangi jumlah tambahan.
          Pagu diambil dari rincian {terisi?.uji_coba ? `uji coba "${terisi.uji_coba}"` : "anggaran utama"} dan digabung per kelompok, jadi antar rekeningnya mungkin perlu digeser.
        </p>
      {/if}
    {:else if !penjagaan.length}
      <div class="card kosong"><p class="info">Belum ada pagu, rencana, atau realisasi gaji untuk dijaga. Mulai dari Rencana setahun.</p></div>
    {:else}
      <div class="card daftar atas">
        <table>
          <thead><tr><th></th><th class="kanan">Pagu</th><th class="kanan">Realisasi</th><th class="kanan">Rencana belum dibayar</th><th class="kanan">Sisa kredit akhir tahun</th></tr></thead>
          <tbody>
            {#each jumlahJaga as j}
              <tr><td>{j.judul}</td><td class="kanan">{formatRp(j.pagu)}</td><td class="kanan">{formatRp(j.realisasi)} <span class="kecil">({tulisPersen(j.realisasi, j.pagu)})</span></td><td class="kanan">{formatRp(j.sisa)}</td><td class="kanan" class:lebih={j.selisih < -0.5}><b>{formatRp(j.selisih)}</b></td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      <p class="info jarak">
        {#if kurang.length}
          <strong class="lebih">{kurang.length} rekening diperkirakan kurang, jumlahnya {formatRp(kurang.reduce((n, b) => n - b.selisih, 0))}.</strong>
        {:else if !tanpaRencana}
          Kredit semua rekening diperkirakan cukup sampai akhir tahun.
        {/if}
        {#if tanpaRencana}{tanpaRencana} rekening belum punya rencana, jadi kecukupannya belum bisa diperkirakan.{/if}
        Pagu diambil dari rincian {terisi?.uji_coba ? `uji coba "${terisi.uji_coba}"` : "anggaran utama"}.
      </p>
      <div class="card daftar">
        <table>
          <thead><tr><th>Rekening</th><th class="kanan">Pagu</th><th class="kanan">Realisasi</th><th class="kanan">Rencana belum dibayar</th><th class="kanan">Sisa kredit akhir tahun</th><th>Keterangan</th></tr></thead>
          <tbody>
            {#each penjagaan as b (b.kode)}
              <tr>
                <td>{b.uraian}<br /><span class="kode">{b.kode}</span></td>
                <td class="kanan">{formatRp(b.pagu)}</td>
                <td class="kanan">{formatRp(b.realisasi)}</td>
                <td class="kanan">{b.tanpaRencana ? "-" : formatRp(b.sisa_kebutuhan)}</td>
                <td class="kanan" class:lebih={b.selisih < -0.5}>{formatRp(b.selisih)}</td>
                <td class="satu-baris" class:lebih={b.selisih < -0.5}>{b.habis ? `Tidak cukup mulai ${b.habis}` : b.tanpaRencana ? "Belum ada rencana" : "Cukup"}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>

  {#if tab === "rencana"}
    <div class="aksi bawah">
      <button class="btn btn-primary" disabled={sibuk || subId === null || hitungan.every(b => b.rencana === null)} onclick={periksa}>Periksa untuk rincian</button>
      <div class="angka">
        {#each ringkas as r}
          <div>
            <span>{r.judul}</span><b>{formatRp(r.rencana)}</b>
            {#if r.kebutuhan}<span class:lebih={r.rencana < r.kebutuhan}>{r.rencana < r.kebutuhan ? "Kurang" : "Cadangan"} {formatRp(Math.abs(r.rencana - r.kebutuhan))} ({tulisPersen(Math.abs(r.rencana - r.kebutuhan), r.kebutuhan)})</span>{/if}
          </div>
        {/each}
        {#if sub}
          <div><span>Total sub kegiatan</span><b>{formatRp(totalSesudah)}</b><span class:lebih={totalSesudah > sub.pagu + 0.5}>{totalSesudah > sub.pagu + 0.5 ? "Melebihi pagu" : "Sisa pagu"} {formatRp(Math.abs(sub.pagu - totalSesudah))}</span></div>
        {:else}
          <span class="info">Belum ada sub kegiatan gaji di tahun ini, jadi hitungan ini belum bisa diisikan ke rincian.</span>
        {/if}
      </div>
    </div>
  {:else if bisaDiteruskan}
    <div class="aksi bawah">
      <button class="btn btn-ghost" onclick={lanjutkan}>Pakai untuk bulan sesudahnya</button>
      <span class="info">{namaRekening(bisaDiteruskan.kode)}, mulai {namaPeriode(bisaDiteruskan.periode)}: {formatRp(Number(isi.bulan[bisaDiteruskan.kode][bisaDiteruskan.periode]))}</span>
    </div>
  {/if}
{/if}

<Modal open={menempel} judul="Tempel dari Excel" lebar={720} onclose={() => menempel = false}>
  <div class="tempelan">
    <label>Diisikan ke
      <select class="input" bind:value={tujuan}>
        <option value="sekali">Sekali bayar</option>
        <option value="rencana">Rencana setahun</option>
        {#each periode as p}<option value="nyata-{p.id}">Realisasi {p.nama}</option>{/each}
      </select>
    </label>
    {#if !tempelan}
      <p class="info">Pilih tabelnya mulai dari judul kolom, termasuk kolom kode rekening, lalu salin dan tempel di bawah.</p>
      <textarea class="input" rows="11" aria-label="Tempelan dari Excel" bind:value={teks} placeholder={"Kode rekening\tUraian\tJumlah\n5.1.01.01.001.00001\tBelanja Gaji Pokok PNS\t1.000.000"}></textarea>
      <div class="aksi">
        <button class="btn btn-primary" disabled={!teks.trim() || sibuk} onclick={bacaTempelan}>Baca</button>
        <button class="btn btn-ghost" onclick={() => menempel = false}>Batal</button>
      </div>
    {:else}
      <label>Kolom nominal
        <select class="input" bind:value={pilihan}>
          {#each tempelan.kolom as k, i}<option value={i}>{k.judul} ({formatRp(k.total)})</option>{/each}
        </select>
      </label>
      <p class="info">{tempelan.baris.length} rekening terbaca. Isian yang sudah ada untuk rekening itu akan diganti. Rincian anggaran tidak berubah.</p>
      <div class="aksi">
        <button class="btn btn-primary" onclick={pakaiTempelan}>Masukkan</button>
        <button class="btn btn-ghost" onclick={() => tempelan = null}>Kembali</button>
      </div>
    {/if}
  </div>
</Modal>

<style>
  .cara { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-bottom: 12px; }
  .cara .tempel { margin-left: auto; }
  .pilih-sub { width: auto; max-width: 320px; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .isian { padding: 12px 16px; margin-bottom: 12px; }
  .info { font-size: 13px; color: var(--text-2); }
  .thr { margin-top: 12px; }
  .jarak { margin: 12px 0; }
  .kosong { padding: 40px; text-align: center; }
  .kosong .btn { margin-top: 12px; }
  .kotak { display: grid; grid-template-columns: repeat(4, 1fr); align-items: end; gap: 12px; }
  .kotak label, .tempelan label { display: block; font-size: 12px; color: var(--text-2); }
  .isian > summary { margin: 0; }
  .isian[open] > summary { margin-bottom: 14px; }
  summary { margin: 14px 0 10px; font-size: 13px; color: var(--text-2); cursor: pointer; }
  details { margin-bottom: 10px; }
  details .info { margin-top: 10px; }
  .tempelan { display: flex; flex-direction: column; gap: 12px; }
  .tempelan textarea { font-family: monospace; font-size: 12px; resize: vertical; white-space: pre; }
  .aksi { display: flex; align-items: center; gap: 10px; }
  /* Menutup jarak bawah <main>, supaya tabel tidak tampak di bawah tombol */
  .bawah { position: sticky; bottom: -32px; z-index: 3; will-change: transform; margin-top: 12px; padding: 12px 0; background: var(--bg); }
  .angka { display: flex; gap: 40px; padding: 14px 16px; margin-bottom: 12px; font-variant-numeric: tabular-nums; }
  .angka span { display: block; font-size: 12px; color: var(--text-2); }
  .angka b { font-size: 15px; }
  .angka .lebih { color: var(--danger); }
  .bawah .angka { padding: 0; margin: 0; gap: 28px; }
  .bawah .angka > div { white-space: nowrap; }
  .daftar { padding: 0; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); }
  tr:last-child td { border-bottom: none; }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .satu-baris { white-space: nowrap; }
  /* Tujuh kolom, jadi judulnya boleh dua baris */
  .cukup { overflow-x: auto; }
  .cukup th { white-space: normal; vertical-align: bottom; }
  .cukup th, .cukup td { padding: 8px 10px; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .kecil { font-size: 12px; }
  .tautan { padding: 0; border: none; background: none; color: var(--accent); font: inherit; cursor: pointer; text-decoration: underline; }
  .redup { color: var(--text-2); }
  .lebih { color: var(--danger); }
  .catatan { margin-top: 10px; }
  .isi { width: 170px; }
  /* Placeholder di sini angka hasil hitungan, jadi harus terbaca */
  .isi :global(input::placeholder), .matriks :global(input::placeholder) { color: var(--text-2); opacity: 1; }
  .isi .kecil { display: block; margin-top: 3px; text-align: right; color: var(--text-2); }
  /* Tinggi dibatasi supaya judul bulan dan nama rekening tetap terlihat saat digulir */
  .gulir { padding: 0; overflow: auto; max-height: calc(100vh - 290px); min-height: 260px; }
  .matriks { width: max-content; border-collapse: separate; border-spacing: 0; }
  .matriks td { padding: 5px 4px; vertical-align: middle; }
  .matriks th, .matriks th.tetap { position: sticky; top: 0; z-index: 1; padding: 8px; }
  .matriks .tetap { position: sticky; left: 0; z-index: 1; width: 230px; min-width: 230px; max-width: 230px; padding: 6px 12px; background: var(--surface); border-right: 1px solid var(--border); }
  .matriks th.tetap { z-index: 2; background: var(--surface-2); }
  .matriks :global(.rupiah) { width: 118px; }
  .matriks :global(input) { padding: 6px 8px; font-size: 12px; }
  .matriks tfoot td, .matriks .jumlah { padding: 8px; font-weight: 600; }
  /* Tanpa will-change, WebKitGTK bisa tetap menampilkan jumlah lama setelah angkanya berganti */
  .matriks tfoot td { position: sticky; bottom: 0; will-change: transform; background: var(--surface-2); }
  .matriks tfoot .tetap { z-index: 2; background: var(--surface-2); }
</style>
