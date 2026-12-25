<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { formatRp, formatWaktu } from "$lib/format";
  import { tulisPersen } from "$lib/ancer";
  import {
    bagianItem, fisikGaji, GABUNGAN, gabungFisik, lebih, METODE, persenFisik, persenLaporan, sampai, statusFisik,
    type Bagian, type Gabungan, type ItemFisik as Item, type Metode,
  } from "$lib/fisik";
  import { bacaIsian, PILIHAN_BULAN, type IsianGaji } from "$lib/gaji";
  import { namaBulan, type DaftarKredit } from "$lib/kredit";
  import { salin } from "$lib/salin";
  import { toast } from "$lib/stores/toast";
  import Modal from "$lib/components/Modal.svelte";

  interface Rekening { kode: string; uraian: string; nilai: number; lpj: number | null; item: Item[]; }
  interface Sub { kode: string; uraian: string; program: string; bidang: string | null; rekening: Rekening[]; }
  interface Bidang { nama: string; sub: number; item: number; masuk: (string | null)[]; }
  interface Daftar { tahun: number; dasar: string; bidang: Bidang[]; sub: Sub[]; gabungan: Gabungan; penanda: Penanda;
    keuangan: { kode: string; uraian: string; pagu: number; realisasi: number }[];
  }
  interface Penanda { opd: string; jabatan: string; nama: string; }
  interface ItemLaporan { rekening: string; uraian: string; metode: string; target: string; diterima: string; persen: number; bukti: string; }
  interface Masuk { bidang: string; bulan: number; terisi: number; kosong: number; tidak_dikenali: string[]; }
  type Saringan = "sub" | "ada" | "tanpa_bukti" | "lebih" | "beda" | "gaji" | "semua";

  let memuat = $state(true);
  let sibuk = $state(false);
  let anggaranId = $state<number | null>(null);
  let bulan = $state(String(new Date().getMonth() + 1));
  let data = $state<Daftar | null>(null);
  let hasil = $state<Masuk[] | null>(null);
  let kredit = $state<DaftarKredit | null>(null);
  let gaji = $state<IsianGaji | null>(null);
  /** Item yang sedang diganti cara hitungnya */
  let mengatur = $state<{ item: Item; metode: Metode; target: string; rinci: boolean; volume: string; satuan: string; selesai: boolean; alasan: string } | null>(null);
  let saringan = $state<Saringan>("sub");
  let cari = $state("");
  let buka = $state<Record<string, boolean>>({});

  const ada = (i: Item) => sampai(i) > 0;
  const tanpaBukti = (i: Item) => ada(i) && !i.bukti.length;
  const beda = (r: Rekening) => r.lpj !== null && Math.abs(r.lpj - r.nilai) >= 1;
  const tulisVolume = (n: number) => new Intl.NumberFormat("id-ID", { maximumFractionDigits: 2 }).format(n || 0);

  const rekening = $derived(data?.sub.flatMap(s => s.rekening) ?? []);
  const adaLpj = $derived(rekening.some(r => r.lpj !== null));
  const item = $derived(rekening.flatMap(r => r.item));
  // LPJ yang bulannya terlewat membuat kali pembayaran tidak bisa dipastikan
  const barisGaji = $derived.by(() => {
    const isi = gaji;
    if (!kredit || !isi) return [];
    return kredit.baris.filter(k => /^5\.1\.01\.0[12]/.test(k.kode) && (k.pagu_sipd || k.pagu_rincian || k.realisasi))
      .map(k => ({ ...k, ...fisikGaji(k, Number(bulan), isi), pagu: k.pagu_sipd ?? k.pagu_rincian ?? 0, dibayar: k.bulan.slice(0, Number(bulan)).reduce<number>((n, x) => n + (x ?? 0), 0) }));
  });
  const lpjKurang = $derived(PILIHAN_BULAN.slice(0, Number(bulan)).filter(b => !kredit?.laporan.some(l => l.bulan === Number(b.id))).map(b => b.nama));
  const jumlah = $derived({
    ada: item.filter(ada).length, tanpa_bukti: item.filter(tanpaBukti).length, lebih: item.filter(lebih).length,
    beda: rekening.filter(beda).length, semua: item.length,
  });
  const tanpaBidang = $derived(data?.sub.filter(s => !s.bidang).length ?? 0);
  const tampil = $derived.by(() => {
    const kata = cari.trim().toLowerCase();
    return (data?.sub ?? []).flatMap(s => {
      const rek = s.rekening.flatMap(r => {
        if (saringan === "beda" && !beda(r)) return [];
        const item = r.item.filter(i =>
          (saringan === "ada" ? ada(i) : saringan === "tanpa_bukti" ? tanpaBukti(i) : saringan === "lebih" ? lebih(i) : true)
          && (!kata || `${s.kode} ${s.uraian} ${s.bidang ?? ""} ${r.kode} ${r.uraian} ${i.uraian} ${i.spesifikasi}`.toLowerCase().includes(kata)));
        return item.length ? [{ ...r, item }] : [];
      });
      return rek.length ? [{ ...s, rekening: rek }] : [];
    });
  });
  // LPJ dan Master Data bisa menulis nol di depan kode dengan cara berbeda
  const kunci = (kode: string) => kode.split(".").map(k => k.replace(/^0+(?=.)/, "")).join(".");
  const awalan = (kode: string) => kode.split(".").slice(0, 3).join(".");
  /** Satu baris per sub kegiatan untuk laporan daerah, termasuk yang isinya gaji */
  const laporan = $derived.by(() => {
    if (!data) return [];
    const isi = new Map<string, { kode: string; uraian: string; bidang: string | null; program: string; gaji: boolean; bagian: Bagian[]; item: ItemLaporan[] }>();
    // Yang hanya ada di gaji atau LPJ mengikuti nama program sub kegiatan lain yang seprogram
    const program = new Map(data.sub.map(s => [awalan(s.kode), s.program]));
    const baru = (kode: string, uraian: string) => ({ kode, uraian, bidang: null, program: program.get(awalan(kode)) ?? awalan(kode), gaji: false, bagian: [], item: [] });
    for (const s of data.sub) isi.set(kunci(s.kode), { kode: s.kode, uraian: s.uraian, bidang: s.bidang, program: s.program, gaji: false,
      bagian: bagianItem(s.rekening.flatMap(r => r.item), Number(bulan)),
      item: s.rekening.flatMap(r => r.item.filter(i => i.target > 0).map(i => ({
        rekening: r.kode, uraian: i.uraian, metode: METODE[i.cara.metode].nama, target: `${tulisVolume(i.target)} ${i.ukuran}`,
        diterima: tulisVolume(sampai(i)), persen: persenFisik(i, Number(bulan)), bukti: i.bukti.map(b => b[1]).join("; "),
      }))),
    });
    for (const g of barisGaji) {
      if (!g.setahun || !g.pagu) continue;
      const k = kunci(g.kode_sub);
      const sub = isi.get(k) ?? baru(g.kode_sub, g.uraian_sub);
      sub.gaji = true;
      sub.bagian.push({ pagu: g.pagu, persen: g.kali / g.setahun });
      sub.item.push({ rekening: g.kode, uraian: g.uraian, metode: "Kali pembayaran", target: `${g.setahun} kali`, diterima: String(g.kali), persen: g.kali / g.setahun, bukti: "" });
      isi.set(k, sub);
    }
    const uang = new Map(data.keuangan.map(k => [kunci(k.kode), k]));
    for (const [k, u] of uang) if (!isi.has(k)) isi.set(k, baru(u.kode, u.uraian));
    return [...isi].map(([k, s]) => {
      const lpj = uang.get(k), rincian = s.bagian.reduce((n, b) => n + b.pagu, 0);
      // Pagu menurut LPJ, supaya persen keuangannya sama dengan SIPD
      const pagu = lpj?.pagu || rincian;
      return {
        ...s, pagu, beda: !!lpj && Math.abs(lpj.pagu - rincian) >= 1, realisasi: lpj?.realisasi ?? null, keuangan: lpj && pagu ? lpj.realisasi / pagu : null,
        fisik: gabungFisik(s.bagian, data!.gabungan), status: statusFisik(s.bagian),
      };
    }).sort((a, b) => a.kode.localeCompare(b.kode));
  });
  const perSub = $derived(new Map(laporan.map(l => [l.kode, l])));
  const laporanTampil = $derived(laporan.filter(l => `${l.kode} ${l.uraian} ${l.bidang ?? ""}`.toLowerCase().includes(cari.trim().toLowerCase())));
  type Status = ReturnType<typeof statusFisik>;
  const tulisStatus = (n: Status) => `${n.selesai} selesai, ${n.berjalan} berjalan, ${n.belum} belum mulai`;

  async function aturGabungan(cara: Gabungan) {
    try { await invoke("atur_gabungan_fisik", { cara }); await muat(); }
    catch (e) { toast.error(String(e)); }
  }

  let cetak = $state<(Penanda & { tempat_tanggal: string; rincian: boolean }) | null>(null);
  const bukaCetak = () => { if (data) cetak = { ...data.penanda, tempat_tanggal: "", rincian: false }; };

  async function simpanLaporan(jenis: "pdf" | "xlsx") {
    if (!cetak || !data) return;
    const { opd, jabatan, nama } = cetak;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({ filters: [{ name: jenis === "pdf" ? "PDF" : "Excel", extensions: [jenis] }], defaultPath: `Laporan Realisasi ${namaBulan(Number(bulan))} ${data.tahun}.${jenis}` });
      if (!path) return;
      sibuk = true;
      await invoke("ekspor_laporan_realisasi", { path, laporan: susunLaporan() });
      await invoke("simpan_penanda_tangan", { penanda: { opd, jabatan, nama } });
      data.penanda = { opd, jabatan, nama };
      toast.success(`Laporan tersimpan di ${path}`);
      cetak = null;
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  function susunLaporan() {
    const digabung = data!.gabungan !== "tidak";
    return {
      ...cetak, tahun: data!.tahun, bulan: Number(bulan), gabungan: digabung ? GABUNGAN[data!.gabungan].nama : null,
      catatan: [
        ...(data!.keuangan.length ? ["Realisasi keuangan menurut LPJ Fungsional SIPD."] : [`Realisasi keuangan belum ada karena LPJ ${namaBulan(Number(bulan))} belum diunggah.`]),
        ...(digabung ? [`Fisik sub kegiatan digabung dari itemnya dengan cara ${GABUNGAN[data!.gabungan].nama.toLowerCase()}.`] : []),
        ...(lpjKurang.length && laporan.some(l => l.gaji) ? [`Fisik gaji belum lengkap karena LPJ ${lpjKurang.join(", ")} belum diunggah.`] : []),
      ],
      sub: laporan.map(l => ({
        kode: l.kode, uraian: l.uraian, program: l.program, pagu: l.pagu, realisasi: l.realisasi, fisik: l.fisik, keterangan: tulisStatus(l.status).replace(" mulai", ""), item: l.item,
      })),
    };
  }

  /** Dipisah tab, supaya masuk ke kolomnya masing-masing saat ditempel di Excel */
  function salinLaporan() {
    const tulis = (n: number | null) => n === null ? "" : persenLaporan(n);
    const digabung = data?.gabungan !== "tidak";
    const baris = [
      ["Kode", "Sub kegiatan", "Pagu", ...(digabung ? ["Fisik (%)"] : []), "Keuangan (%)", "Selesai", "Berjalan", "Belum mulai"],
      ...laporanTampil.map(l => [l.kode, l.uraian, Math.round(l.pagu), ...(digabung ? [tulis(l.fisik)] : []), tulis(l.keuangan), l.status.selesai, l.status.berjalan, l.status.belum]),
    ];
    salin(baris.map(b => b.join("\t")).join("\n"), `${laporanTampil.length} sub kegiatan`);
  }
  const terbuka = (kode: string) => buka[kode] ?? (saringan !== "semua" || cari.trim() !== "");

  onMount(async () => {
    try {
      const t = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id });
      const h = await invoke<{ isi: Record<string, unknown> | null }>("get_hitungan_gaji", { anggaranId: id });
      gaji = bacaIsian(h.isi, t.tahun);
      kredit = await invoke<DaftarKredit>("get_kredit", { anggaranId: id });
      anggaranId = id;
      await muat();
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muat() {
    data = await invoke<Daftar>("get_realisasi_fisik", { anggaranId, bulan: Number(bulan) });
  }
  const muatUlang = () => muat().catch(e => toast.error(String(e)));

  async function buatLembar() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const folder = await open({ directory: true, title: "Simpan lembar di folder" });
      if (!folder) return;
      sibuk = true;
      const nama = await invoke<string[]>("buat_lembar_fisik", { anggaranId, bulan: Number(bulan), folder });
      toast.success(`${nama.length} lembar tersimpan di ${folder}`);
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  async function masukkan() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const paths = await open({ multiple: true, filters: [{ name: "Lembar dari bidang", extensions: ["xlsx"] }] });
      if (!paths?.length) return;
      sibuk = true;
      hasil = await invoke<Masuk[]>("masukkan_lembar_fisik", { anggaranId, paths });
      bulan = String(Math.max(...hasil.map(h => h.bulan)));
      saringan = "ada";
      await muat();
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  const satuanBulan = (i: Item) => /\b(bulan|ob)\b/i.test(i.satuan);
  const aturCara = (i: Item) => mengatur = {
    item: i, metode: i.cara.metode, alasan: i.cara.alasan, selesai: i.cara.selesai !== null,
    target: i.cara.metode === "B" && i.cara.target !== null ? String(i.cara.target) : satuanBulan(i) ? "" : "12",
    rinci: i.cara.metode === "A" && i.cara.target !== null,
    volume: i.cara.metode === "A" ? String(i.cara.target ?? "") : "", satuan: i.cara.satuan ?? "",
  };

  async function simpanCara(e: SubmitEvent) {
    e.preventDefault();
    if (!mengatur) return;
    const { item, metode, target, rinci, volume, satuan, selesai, alasan } = mengatur;
    const dirinci = metode === "A" && rinci;
    try {
      await invoke("atur_cara_fisik", { anggaranId, itemId: item.id, cara: {
        metode, alasan, satuan: dirinci ? satuan : null,
        target: metode === "B" && target ? Number(target) : dirinci ? Number(volume) : null,
        selesai: selesai ? item.cara.selesai ?? Number(bulan) : null,
      } });
      mengatur = null;
      await muat();
    } catch (e) { toast.error(String(e)); }
  }

  async function kembaliBawaan() {
    try {
      await invoke("atur_cara_fisik", { anggaranId, itemId: mengatur?.item.id, cara: null });
      mengatur = null;
      await muat();
    } catch (e) { toast.error(String(e)); }
  }
</script>

<div class="page-header kepala">
  <div>
    <h2>Realisasi Fisik</h2>
    <p>Barang dan jasa yang sudah diterima, walaupun belum dibayar. Dikumpulkan dari lembar Excel yang diisi bidang dan sekretariat setiap bulan.</p>
  </div>
  {#if data?.sub.length}
    <div class="aksi">
      <select class="input bulan" aria-label="Bulan" bind:value={bulan} onchange={muatUlang}>{#each PILIHAN_BULAN as b}<option value={b.id}>{b.nama}</option>{/each}</select>
      <button class="btn btn-ghost" disabled={sibuk || !data.bidang.length} onclick={buatLembar}>Buat lembar</button>
      <button class="btn btn-primary" disabled={sibuk} onclick={masukkan}>{sibuk ? "Memproses..." : "Masukkan lembar"}</button>
    </div>
  {/if}
</div>

{#if memuat}
  <p class="info">Memuat...</p>
{:else if anggaranId === null}
  <div class="card kosong"><p class="info">Belum ada tahun anggaran aktif.</p><a class="btn btn-primary" href="/tahun-anggaran">Buat tahun anggaran</a></div>
{:else if !data?.sub.length}
  <div class="card kosong"><p class="info">Belum ada rincian belanja di tahun ini, jadi belum ada item yang bisa dibuatkan lembar.</p><a class="btn btn-primary" href="/anggaran/sub">Buka Rincian Belanja</a></div>
{:else}
  <div class="card daftar jarak">
    <table>
      <thead><tr><th>Bidang</th><th class="kanan">Sub kegiatan</th><th class="kanan">Item</th><th>Lembar {namaBulan(Number(bulan))}</th><th class="kanan"><a class="tautan" href="/master-data?tab=bidang">Atur bidang</a></th></tr></thead>
      <tbody>
        {#each data.bidang as b (b.nama)}
          {@const waktu = b.masuk[Number(bulan) - 1]}
          <tr><td>{b.nama}</td><td class="kanan">{b.sub}</td><td class="kanan">{b.item}</td><td colspan="2">{#if waktu}Masuk {formatWaktu(waktu)}{:else}<span class="redup">Belum masuk</span>{/if}</td></tr>
        {/each}
        {#if tanpaBidang}
          <tr><td colspan="5" class="awas">{tanpaBidang} sub kegiatan belum punya bidang, jadi belum ikut dibuatkan lembar. Pasang bidangnya di <a class="tautan" href="/master-data?tab=bidang">Master Data</a>.</td></tr>
        {/if}
      </tbody>
    </table>
  </div>

  <div class="cara">
    {#each [["sub", `Per sub kegiatan (${laporan.length})`], ["ada", `Sudah ada realisasi (${jumlah.ada})`], ...(jumlah.tanpa_bukti ? [["tanpa_bukti", `Tanpa bukti (${jumlah.tanpa_bukti})`]] : []), ...(jumlah.lebih ? [["lebih", `Melebihi target (${jumlah.lebih})`]] : []), ...(adaLpj ? [["beda", `Beda dengan LPJ (${jumlah.beda})`]] : []), ["semua", `Semua item (${jumlah.semua})`], ...(barisGaji.length ? [["gaji", `Gaji (${barisGaji.length})`]] : [])] as [id, label]}
      <button class="btn btn-ghost" class:dipilih={saringan === id} aria-pressed={saringan === id} onclick={() => { saringan = id as Saringan; buka = {}; }}>{label}</button>
    {/each}
    <input class="input cari" type="search" placeholder="Cari item, sub kegiatan, atau bidang" aria-label="Cari item, sub kegiatan, atau bidang" bind:value={cari} />
  </div>
  <p class="info jarak">
    {#if saringan === "gaji"}
      Dihitung dari kali pembayaran di LPJ dibagi jumlah pembayaran setahun menurut <a class="tautan" href="/alat/gaji">Gaji & TPP</a>.
      {#if lpjKurang.length}<span class="awas">LPJ {lpjKurang.join(", ")} belum diunggah, jadi pembayarannya belum terhitung.</span>{/if}
      TPP dihitung menurut bagian TPP pada THR dan gaji ke-13 di sana. Kalau daerah tidak membayarnya, isi 0%.
    {:else if saringan === "sub"}
      {GABUNGAN[data.gabungan].arti} Item menurut {data.dasar}, dan keuangan menurut LPJ {namaBulan(Number(bulan))}{adaLpj ? "" : " yang belum diunggah"}.
      {#if lpjKurang.length && laporan.some(l => l.gaji)}<span class="awas">LPJ {lpjKurang.join(", ")} belum diunggah, jadi fisik gaji belum lengkap.</span>{/if}
    {:else}
      Item menurut {data.dasar}. Persentase item apa adanya. Klik metodenya kalau cara hitungnya kurang tepat.
      {#if !adaLpj}Unggah LPJ {namaBulan(Number(bulan))} di <a class="tautan" href="/anggaran/keuangan">Realisasi Keuangan</a> untuk mencocokkan nilainya.{/if}
    {/if}
  </p>

  {#if saringan === "sub"}
    <div class="gabungan">
      <label class="info">Cara menggabungkan item
        <select class="input" value={data.gabungan} onchange={e => aturGabungan(e.currentTarget.value as Gabungan)}>{#each Object.entries(GABUNGAN) as [id, g]}<option value={id}>{g.nama}</option>{/each}</select>
      </label>
      <div class="aksi">
        <button class="btn btn-ghost" disabled={!laporanTampil.length} onclick={salinLaporan}>Salin</button>
        <button class="btn btn-ghost" disabled={!laporan.length} onclick={bukaCetak}>Buat laporan</button>
      </div>
    </div>
    <div class="card daftar">
      <table>
        <thead><tr><th>Sub kegiatan</th><th>Item</th><th class="kanan">Pagu</th>{#if data.gabungan !== "tidak"}<th class="kanan">Fisik</th>{/if}<th class="kanan">Keuangan</th></tr></thead>
        <tbody>
          {#each laporanTampil as l (l.kode)}
            <tr>
              <td><span class="kode">{l.kode}</span><br />{l.uraian}</td>
              <td class="status">{tulisStatus(l.status)}</td>
              <td class="kanan">{formatRp(l.pagu)}{#if l.beda}<br /><span class="kecil awas">Rincian berbeda dengan LPJ</span>{/if}</td>
              {#if data.gabungan !== "tidak"}<td class="kanan"><b>{l.fisik === null ? "-" : `${persenLaporan(l.fisik)}%`}</b></td>{/if}
              <td class="kanan">{l.keuangan === null ? "-" : `${persenLaporan(l.keuangan)}%`}{#if l.realisasi !== null}<br /><span class="kecil">{formatRp(l.realisasi)}</span>{/if}</td>
            </tr>
          {:else}
            <tr><td colspan="5" class="info">Tidak ada yang cocok dengan pencarian ini.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if saringan === "gaji"}
    <div class="card daftar">
      <table>
        <thead><tr><th>Rekening</th><th class="kanan">Setahun</th><th class="kanan">Dibayar</th><th class="kanan">Fisik</th><th class="kanan">Keuangan</th></tr></thead>
        <tbody>
          {#each barisGaji.filter(k => `${k.kode_sub} ${k.kode} ${k.uraian}`.toLowerCase().includes(cari.trim().toLowerCase())) as k (`${k.kode_sub}|${k.kode}`)}
            <tr>
              <td><span class="kode">{k.kode}</span><br />{k.uraian}</td>
              <td class="kanan">{k.setahun} kali</td>
              <td class="kanan">{k.kali} kali</td>
              <td class="kanan"><b>{tulisPersen(k.kali, k.setahun)}</b></td>
              <td class="kanan">{tulisPersen(k.dibayar, k.pagu)}<br /><span class="kecil">{formatRp(k.dibayar)}</span></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if !tampil.length}
    <div class="card kosong"><p class="info">{cari.trim() ? "Tidak ada yang cocok dengan pencarian ini." : saringan === "ada" ? `Belum ada realisasi fisik sampai ${namaBulan(Number(bulan))}. Buat lembarnya, kirim ke bidang, lalu masukkan setelah diisi.` : saringan !== "beda" ? "Tidak ada item di saringan ini." : "Semua rekening sama dengan LPJ."}</p></div>
  {:else}
    <div class="card daftar">
      <table>
        <thead><tr><th>Item</th><th>Metode</th><th class="kanan">Target</th><th class="kanan">Diterima</th><th class="kanan">Bulan ini</th><th class="kanan">Fisik</th><th class="kanan">Dibayar</th></tr></thead>
        {#each tampil as s (s.kode)}
          {@const l = perSub.get(s.kode)}
          <tbody>
            <tr class="sub">
              <td colspan="5">
                <button class="lipat" aria-expanded={terbuka(s.kode)} onclick={() => buka[s.kode] = !terbuka(s.kode)}>
                  <span class="panah" aria-hidden="true">{terbuka(s.kode) ? "▾" : "▸"}</span>
                  <span><span class="kode">{s.kode}</span> <span class="redup">{s.bidang ?? "Belum ada bidang"}</span><br />{s.uraian}<br /><span class="kecil">{l ? tulisStatus(l.status) : ""}</span></span>
                </button>
              </td>
              <td class="kanan">{l && l.fisik !== null ? `${persenLaporan(l.fisik)}%` : ""}</td><td></td>
            </tr>
            {#if terbuka(s.kode)}
              {#each s.rekening as r (r.kode)}
                <tr class="rek">
                  <td colspan="6" class="anak"><span class="kode">{r.kode}</span> {r.uraian}</td>
                  <td class="kanan">{formatRp(r.nilai)}{#if r.lpj !== null}<br /><span class="kecil" class:awas={beda(r)}>{beda(r) ? `LPJ ${formatRp(r.lpj)}` : "Sama dengan LPJ"}</span>{/if}</td>
                </tr>
                {#each r.item as i (i.id)}
                  <tr>
                    <td class="cucu">{i.uraian}{#if i.spesifikasi}<br /><span class="kecil">{i.spesifikasi}</span>{/if}{#each i.bukti as [b, teks]}<br /><span class="kecil">Bukti {namaBulan(b)}: {teks}</span>{/each}</td>
                    <td>{#if i.volume}<button class="metode" title="Ganti cara menghitung" onclick={() => aturCara(i)}>{METODE[i.cara.metode].nama}</button>{#if i.cara.alasan || i.cara.metode !== i.bawaan}<br /><span class="kecil">{i.cara.alasan || "Diganti"}</span>{/if}{/if}</td>
                    <td class="kanan">{#if i.volume}{tulisVolume(i.target)}<br /><span class="kecil">{i.ukuran}</span>{:else}<span class="awas">Tidak ada lagi</span>{/if}</td>
                    <td class="kanan" class:lebih={lebih(i)}>{tulisVolume(sampai(i))}</td>
                    <td class="kanan">{i.bulan_ini === null ? "-" : tulisVolume(i.bulan_ini)}</td>
                    <td class="kanan"><b>{i.target ? tulisPersen(persenFisik(i, Number(bulan)), 1) : "-"}</b></td>
                    <td class="kanan">{formatRp(i.nilai)}<br /><span class="kecil">dari {formatRp(i.volume * i.harga)}</span></td>
                  </tr>
                {/each}
              {/each}
            {/if}
          </tbody>
        {/each}
      </table>
    </div>
  {/if}
{/if}

<Modal open={mengatur !== null} judul="Cara menghitung realisasi fisik" onclose={() => mengatur = null}>
  {#if mengatur}
    <form onsubmit={simpanCara}>
      <p class="hasil"><strong>{mengatur.item.uraian}</strong><br /><span class="kecil">{tulisVolume(mengatur.item.volume)} {mengatur.item.satuan}</span></p>
      {#each Object.entries(METODE) as [id, m] (id)}
        <label class="pilihan"><input type="radio" name="metode" value={id} bind:group={mengatur.metode} /><span>{m.nama}{id === mengatur.item.bawaan ? " (menurut satuannya)" : ""}<br /><span class="kecil">{m.arti}</span></span></label>
      {/each}
      {#if mengatur.metode === "B"}
        <label class="isian">Dihitung dari<select class="input" bind:value={mengatur.target}>
          {#if satuanBulan(mengatur.item)}<option value="">{tulisVolume(mengatur.item.volume)} {mengatur.item.satuan} di anggaran</option>{/if}
          {#each PILIHAN_BULAN as b}<option value={b.id}>{b.id} bulan layanan</option>{/each}
        </select></label>
      {:else if mengatur.metode === "A"}
        <label class="pilihan"><input type="checkbox" bind:checked={mengatur.rinci} /><span>Rinci volumenya sendiri<br /><span class="kecil">Kalau satuan di anggaran belum menunjukkan jumlahnya, misalnya 1 Tahun menjadi 20 Stel.</span></span></label>
        {#if mengatur.rinci}
          <div class="dua"><label class="isian">Jumlah setahun<input class="input" type="number" min="0" step="any" required bind:value={() => mengatur?.volume ?? "", v => { if (mengatur) mengatur.volume = String(v ?? ""); }} /></label><label class="isian">Satuan<input class="input" required bind:value={mengatur.satuan} /></label></div>
        {/if}
      {/if}
      <label class="pilihan"><input type="checkbox" bind:checked={mengatur.selesai} /><span>Sudah selesai walaupun targetnya tidak habis<br /><span class="kecil">Kebutuhannya terpenuhi di bawah pagu, jadi dihitung 100% mulai {namaBulan(mengatur.item.cara.selesai ?? Number(bulan))}.</span></span></label>
      {#if mengatur.metode !== mengatur.item.bawaan || mengatur.selesai || (mengatur.metode === "A" && mengatur.rinci)}
        <label class="isian">Alasan<input class="input" required={mengatur.selesai} bind:value={mengatur.alasan} /></label>
      {/if}
      {#if ada(mengatur.item)}<p class="kecil">Realisasi yang sudah masuk dipindahkan menurut persentasenya. Lembar yang terlanjur dibuat dengan cara lama perlu dibuat ulang.</p>{/if}
      <div class="tutup">
        <button type="button" class="btn btn-ghost" onclick={kembaliBawaan}>Kembalikan ke bawaan</button>
        <button class="btn btn-primary">Simpan</button>
      </div>
    </form>
  {/if}
</Modal>

<Modal open={cetak !== null} judul="Laporan realisasi keuangan dan fisik" onclose={() => cetak = null}>
  {#if cetak}
    <p class="info">Sampai {namaBulan(Number(bulan))} {data?.tahun}, {laporan.length} sub kegiatan.</p>
    <label class="isian">Nama OPD<input class="input" bind:value={cetak.opd} /></label>
    <div class="dua">
      <label class="isian">Jabatan penanda tangan<input class="input" bind:value={cetak.jabatan} /></label>
      <label class="isian">Nama penanda tangan<input class="input" bind:value={cetak.nama} /></label>
    </div>
    <label class="isian">Tempat dan tanggal<input class="input" placeholder="Dikosongkan untuk ditulis tangan" bind:value={cetak.tempat_tanggal} /></label>
    <label class="pilihan"><input type="checkbox" bind:checked={cetak.rincian} /><span>Lampirkan realisasi fisik per item<br /><span class="kecil">Beserta cara menghitung dan buktinya.</span></span></label>
    <div class="tutup">
      <button class="btn btn-ghost" disabled={sibuk} onclick={() => simpanLaporan("xlsx")}>Simpan Excel</button>
      <button class="btn btn-primary" disabled={sibuk} onclick={() => simpanLaporan("pdf")}>Simpan PDF</button>
    </div>
  {/if}
</Modal>

<Modal open={hasil !== null} judul="Lembar sudah masuk" onclose={() => hasil = null}>
  {#each hasil ?? [] as h}
    <p class="hasil"><strong>{h.bidang}, {namaBulan(h.bulan)}</strong><br />{h.terisi} item terisi{h.kosong ? `, ${h.kosong} dibiarkan kosong` : ""}.
      {#if h.tidak_dikenali.length}<br /><span class="awas">{h.tidak_dikenali.length} item tidak disimpan karena sudah tidak ada di anggaran: {h.tidak_dikenali.join(", ")}</span>{/if}</p>
  {/each}
  <div class="tutup"><button class="btn btn-primary" onclick={() => hasil = null}>Tutup</button></div>
</Modal>

<style>
  .kepala { display: flex; justify-content: space-between; align-items: flex-start; gap: 24px; }
  .aksi { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .bulan { width: 130px; }
  .info { font-size: 13px; color: var(--text-2); }
  .jarak { margin: 12px 0; }
  .tautan { color: var(--accent); }
  .kosong { padding: 40px; text-align: center; }
  .kosong .info { max-width: 560px; margin: 0 auto; }
  .kosong .btn { margin-top: 12px; }
  .gabungan { display: flex; justify-content: space-between; align-items: flex-end; margin-bottom: 10px; }
  .gabungan select { display: block; width: 200px; margin-top: 4px; }
  .cara { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .cari { width: 280px; margin-left: auto; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .daftar { padding: 0; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); vertical-align: middle; }
  tbody:last-child tr:last-child td { border-bottom: none; }
  .sub td { background: var(--surface-2); font-weight: 600; }
  .sub .kode, .sub .redup, .sub .kecil { font-weight: 400; }
  .rek td { font-weight: 600; }
  .rek .kecil { font-weight: 400; }
  .anak { padding-left: 34px; }
  .cucu { padding-left: 50px; }
  .lipat { display: flex; gap: 8px; padding: 0; border: none; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .panah { flex-shrink: 0; width: 12px; color: var(--text-2); }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .kode { font-family: monospace; font-size: 12px; font-weight: 400; color: var(--text-2); }
  .kecil { font-size: 12px; color: var(--text-2); }
  .status { font-size: 12px; color: var(--text-2); white-space: nowrap; }
  .redup { color: var(--text-2); font-size: 12px; }
  .lebih { color: var(--danger); }
  .awas, .kecil.awas { color: var(--warning); }
  .metode { padding: 0; border: none; border-bottom: 1px dashed var(--text-2); background: none; color: inherit; font: inherit; cursor: pointer; }
  .pilihan { display: flex; gap: 10px; align-items: flex-start; padding: 8px 0; font-size: 13px; cursor: pointer; }
  .dua { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .isian { display: grid; gap: 6px; margin: 10px 0; font-size: 13px; }
  .hasil { font-size: 13px; margin-bottom: 12px; }
  .tutup { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
