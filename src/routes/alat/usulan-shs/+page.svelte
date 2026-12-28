<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy, onMount } from "svelte";
  import { formatRp } from "$lib/format";
  import { cariNama, kamusRekening, muatKamus } from "$lib/rekening";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";
  import {
    barisKosong, isiKelompok, kekurangan, kurangKertas, namaBerkas, NOMOR_KELOMPOK, REKENING_SIPD, RujukanKelompok, statusResmi, sudahTerbit,
    type BarisUsulan, type Calon, type KelompokAset, type KodeTerbit, type Saran, type Usulan,
  } from "$lib/usulan";
  import DaftarSatuan from "$lib/components/DaftarSatuan.svelte";
  import KertasKerja from "$lib/components/KertasKerja.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import KirimKodeShs from "$lib/components/KirimKodeShs.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import PilihKode from "$lib/components/PilihKode.svelte";

  let memuat = $state(true);
  let tahun = $state<{ id: number; tahun: number } | null>(null);
  let anggaranId = $state<number | null>(null);
  let daftar = $state<Usulan[]>([]);
  let dipilih = $state<number | null>(null);
  let rekening = $state<{ kode: string; uraian: string }[]>([]);
  let rujukan = $state.raw(new RujukanKelompok([], []));
  let ubahPengusul = $state(false);

  const usulan = $derived(daftar.find(u => u.id === dipilih) ?? null);
  const terbit = $derived(usulan?.diajukan ? usulan.baris.filter(sudahTerbit).length : 0);
  const adaTerbit = $derived(daftar.some(u => u.diajukan && u.baris.some(sudahTerbit)));
  const belumLengkap = $derived(usulan?.baris.filter(b => kekurangan(b).length > 0).length ?? 0);
  const kertasKurang = $derived(usulan?.baris.filter(b => kurangKertas(b, usulan).length > 0).length ?? 0);
  const pengusulKosong = $derived(!!usulan && !(usulan.nama.trim() && usulan.jabatan.trim() && usulan.opd.trim()));

  const judulUsulan = (u: Usulan) =>
    [u.nomor.trim(), u.judul.trim()].filter(Boolean).join(" ") || "Usulan tanpa nama";

  onMount(async () => {
    try {
      await muatKamus();
      const t = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      const [a, r] = await Promise.all([
        invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id }),
        invoke<{ kode: string; uraian: string; level: number }[]>("get_semua_rekening"),
      ]);
      rekening = r.filter(x => x.level === 6 && x.kode.startsWith("5")).map(x => ({ kode: x.kode, uraian: cariNama(x.kode, $kamusRekening).nama ?? "(nama belum ada)" }));
      tahun = t;
      anggaranId = a.id;
      await Promise.all([muatUsulan(), muatRujukan()]);
      dipilih = daftar[0]?.id ?? null;
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muatUsulan() { daftar = await invoke<Usulan[]>("get_usulan_shs", { tahunAnggaranId: tahun!.id }); }
  async function muatRujukan() {
    const [kelompok, saran] = await Promise.all([
      rujukan.daftar.length ? rujukan.daftar : invoke<KelompokAset[]>("get_daftar_kelompok_aset"),
      invoke<Saran[]>("get_saran_kelompok_aset", { tahunAnggaranId: tahun!.id }),
    ]);
    rujukan = new RujukanKelompok(kelompok, saran);
  }

  // ── Simpan ──────────────────────────────────────────────────────────────────
  // Tersimpan sendiri sesaat setelah berhenti mengetik. Penyimpanan berurutan, supaya
  // isi yang lebih lama tidak menimpa yang baru.
  let tunda: ReturnType<typeof setTimeout> | undefined;
  let menunggu: Usulan | null = null;
  let antrean: Promise<boolean> = Promise.resolve(true);

  function ubah() {
    menunggu = usulan;
    clearTimeout(tunda);
    tunda = setTimeout(simpan, 500);
  }

  function simpan(): Promise<boolean> {
    clearTimeout(tunda);
    if (menunggu) {
      const isi = $state.snapshot(menunggu) as Usulan;
      menunggu = null;
      antrean = antrean.then(async () => {
        try { await invoke("simpan_usulan_shs", { usulan: isi }); return true; }
        catch (e) { toast.error(`Usulan belum tersimpan: ${e}`); return false; }
      });
    }
    return antrean;
  }
  onDestroy(() => { simpan(); });

  async function pilih(id: number) {
    await simpan();
    dipilih = id;
    ubahPengusul = false;
  }

  async function buat() {
    try {
      await simpan();
      const id = await invoke<number>("buat_usulan_shs", { tahunAnggaranId: tahun!.id });
      await Promise.all([muatUsulan(), muatRujukan()]);
      dipilih = id;
    } catch (e) { toast.error(String(e)); }
  }

  async function impor() {
    try {
      await simpan();
      const { open } = await import("@tauri-apps/plugin-dialog");
      const filePath = await open({ filters: [{ name: "Excel", extensions: ["xlsx", "xls"] }] });
      if (!filePath) return;
      const id = await invoke<number>("impor_usulan_shs", { tahunAnggaranId: tahun!.id, filePath });
      await Promise.all([muatUsulan(), muatRujukan()]);
      dipilih = id;
      toast.success(`${usulan!.baris.length} item terbaca dari file. Kalau sudah dikirim, centang "Sudah diajukan".`, 8000);
    } catch (e) { toast.error(String(e), 10000); }
  }

  async function tandaiDiajukan() {
    const u = usulan!;
    ubah();
    if (!(await simpan())) return;
    await muatUsulan();
    toast.success(u.diajukan
      ? "Item yang lengkap kini ada di SHS Rencana dan bisa dipilih di rincian"
      : "Item usulan ini dikeluarkan dari SHS Rencana");
  }

  /** Pakai SHS resmi di kelompok lain sebagai jawaban item ini, atau batalkan. */
  async function pilihTerbit(b: BarisUsulan, resmiId: number | null) {
    try {
      if (!(await simpan())) return;
      await invoke("pilih_shs_terbit", { tahunAnggaranId: tahun!.id, unik: b.unik, resmiId });
      await muatUsulan();
      toast.success(resmiId ? "Item di rincian sekarang memakai SHS resmi itu. Harganya tidak berubah." : "Item ini kembali menunggu di SHS Rencana");
    } catch (e) { toast.error(String(e)); }
  }

  async function hapus(u: Usulan) {
    if (!(await tanya(`Hapus "${judulUsulan(u)}" beserta ${u.baris.length} itemnya?${u.diajukan ? " SHS Rencananya ikut terhapus." : ""} Harga di rincian tidak berubah.`))) return;
    try {
      await simpan();
      await invoke("hapus_usulan_shs", { id: u.id });
      await muatUsulan();
      dipilih = daftar[0]?.id ?? null;
    } catch (e) { toast.error(String(e)); }
  }

  // ── Isi baris ───────────────────────────────────────────────────────────────

  let memilihKode = $state<{ baris: BarisUsulan; apa: "kode" | "rekening" | "rekening2" } | null>(null);

  /** Item yang dibuka atau ditutup sendiri; sisanya terbuka selama belum lengkap */
  let terbuka = $state<Record<string, boolean>>({});

  function tambahKosong() {
    usulan!.baris.push(barisKosong());
    ubah();
  }

  function pilihKode(kode: string) {
    const { baris, apa } = memilihKode!;
    if (apa === "rekening") {
      baris.rekening = kode;
      isiKelompok(baris, rujukan);
    } else if (apa === "rekening2") {
      baris.rekening2 = kode;
    } else {
      baris.kode = kode;
      const jenis = rujukan.cari(kode)?.jenis || rujukan.pernahDipakai(baris.rekening).find(s => s.kode === kode)?.jenis;
      if (jenis) baris.kelompok = jenis;
    }
    memilihKode = null;
    ubah();
  }

  const SUMBER = { shs: "item di SHS resmi memakai kelompok ini", usulan: "item di usulan Anda memakai kelompok ini" };
  function saranKode(b: BarisUsulan) {
    const diSini = [...new Set(usulan!.baris.filter(x => x !== b && x.kode).map(x => x.kode))];
    return [
      ...rujukan.pasangan(b.rekening).map(d => ({ kode: d.kode, uraian: d.uraian, ket: "Pasangan rekening ini di daftar kodefikasi" })),
      ...rujukan.pernahDipakai(b.rekening).map(s => ({
        kode: s.kode, uraian: rujukan.cari(s.kode)?.uraian ?? "(tidak ada di daftar kodefikasi)", ket: `${s.jumlah} ${SUMBER[s.sumber]}`,
      })),
      ...diSini.map(kode => ({ kode, uraian: rujukan.cari(kode)?.uraian ?? "(tidak ada di daftar kodefikasi)", ket: "Dipakai item lain di usulan ini" })),
    ];
  }

  // Uraian dan spesifikasi memakai dua baris supaya terbaca, tetapi isinya tetap satu baris
  function tanpaBarisBaru(e: KeyboardEvent) { if (e.key === "Enter") e.preventDefault(); }

  const namaKelompok = (kode: string) => [kode, rujukan.cari(kode)?.uraian].filter(Boolean).join(" ");

  function catatanKode(b: BarisUsulan): string | null {
    if (!b.rekening.trim()) return null;
    const p = rujukan.pasangan(b.rekening);
    if (!b.kode.trim()) return p.length ? null : "Rekening ini tidak ada di daftar kodefikasi, jadi kelompoknya perlu Anda pilih.";
    if (p.length && !p.some(d => d.kode === b.kode.trim())) return `Daftar kodefikasi memasangkan rekening ini dengan ${p.map(d => d.kode).join(" atau ")}.`;
    return null;
  }

  // ── Ambil dari rincian ──────────────────────────────────────────────────────

  let mengambil = $state(false);
  let adaResmi = $state(true);
  let calon = $state<Calon[]>([]);
  let centang = $state<Record<number, boolean>>({});
  let kata = $state("");
  let jenisCalon = $state<"semua" | "belum" | "beda">("semua");

  const calonTampil = $derived.by(() => {
    const k = kata.toLowerCase().split(/\s+/).filter(Boolean);
    return calon.map((c, i) => ({ c, i })).filter(({ c }) => {
      if (jenisCalon !== "semua" && (c.harga_resmi.length > 0) !== (jenisCalon === "beda")) return false;
      const teks = `${c.uraian} ${c.spesifikasi} ${c.rekening} ${cariNama(c.rekening, $kamusRekening).nama ?? ""} ${c.sub.join(" ")}`.toLowerCase();
      return k.every(x => teks.includes(x));
    });
  });
  const jumlahCentang = $derived(Object.values(centang).filter(Boolean).length);

  async function bukaCalon() {
    try {
      await simpan();
      const d = await invoke<{ ada_resmi: boolean; calon: Calon[] }>("get_calon_usulan_shs", { anggaranId });
      adaResmi = d.ada_resmi;
      calon = d.calon;
      centang = {};
      kata = "";
      jenisCalon = "semua";
      mengambil = true;
    } catch (e) { toast.error(String(e)); }
  }

  function ambil() {
    const pilihan = calon.filter((_, i) => centang[i]);
    for (const c of pilihan) {
      const b: BarisUsulan = {
        ...barisKosong(), uraian: c.uraian, spesifikasi: c.spesifikasi === "-" ? "" : c.spesifikasi, satuan: c.satuan,
        harga: c.harga, rekening: c.rekening, harga_resmi: c.harga_resmi,
      };
      isiKelompok(b, rujukan);
      usulan!.baris.push(b);
    }
    mengambil = false;
    ubah();
    toast.success(`${pilihan.length} item masuk ke usulan`);
  }

  // ── Kirim kode ke bidang ────────────────────────────────────────────────────

  let kodeTerbit = $state<KodeTerbit[] | null>(null);

  async function bukaKode() {
    try {
      if (!(await simpan())) return;
      kodeTerbit = await invoke<KodeTerbit[]>("get_kode_shs_terbit", { anggaranId });
    } catch (e) { toast.error(String(e)); }
  }

  // ── Ekspor ──────────────────────────────────────────────────────────────────

  async function ekspor() {
    const u = usulan!;
    if ((belumLengkap > 0 || kertasKurang > 0 || pengusulKosong) && !(await tanya(
      [belumLengkap > 0 ? `${belumLengkap} item belum lengkap.` : "", kertasKurang > 0 ? `Dasar harga ${kertasKurang} item belum lengkap.` : "", pengusulKosong ? "Data pengusul belum lengkap." : "", "Bagian yang kosong akan kosong juga di Excel."].filter(Boolean).join(" "),
      { title: "Usulan belum lengkap", confirmLabel: "Tetap ekspor", danger: false },
    ))) return;
    try {
      if (!(await simpan())) return;
      const { save } = await import("@tauri-apps/plugin-dialog");
      const outputPath = await save({ filters: [{ name: "Excel", extensions: ["xlsx"] }], defaultPath: namaBerkas(u, tahun!.tahun) });
      if (!outputPath) return;
      const n = await invoke<number>("export_usulan_shs", { id: u.id, outputPath });
      toast.success(`${n} item tersimpan ke Excel`);
    } catch (e) { toast.error(String(e)); }
  }
</script>

<DaftarSatuan />

<div class="page-header">
  <h2>Usulan SHS</h2>
  <p>Ajukan item yang harganya belum ada di SHS resmi, lengkap dengan kode dan kertas kerjanya.</p>
</div>

{#if memuat}
  <p class="redup">Memuat...</p>
{:else if !tahun}
  <div class="card kosong">
    <p>Belum ada tahun anggaran aktif.</p>
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else if !usulan}
  <div class="card kosong">
    <p>Belum ada usulan untuk {tahun.tahun}. Satu usulan menjadi satu file Excel.</p>
    <div style="display:flex; gap:10px; justify-content:center;">
      <button class="btn btn-primary" onclick={buat}>Buat usulan</button>
      <button class="btn btn-ghost" onclick={impor}>Impor dari Excel</button>
    </div>
  </div>
{:else}
  <div class="baris-atas">
    <select class="input" style="width:auto; max-width:460px;" aria-label="Usulan yang dibuka" value={dipilih} onchange={e => pilih(Number(e.currentTarget.value))}>
      {#each daftar as u (u.id)}
        <option value={u.id}>{judulUsulan(u)} ({u.baris.length} item{u.diajukan ? ", sudah diajukan" : ""})</option>
      {/each}
    </select>
    <button class="btn btn-ghost" onclick={buat}>Usulan baru</button>
    <button class="btn btn-ghost" onclick={impor}>Impor dari Excel</button>
    <span style="flex:1;"></span>
    <button class="btn btn-ghost" onclick={() => hapus(usulan)}>Hapus usulan</button>
    <button class="btn btn-primary" onclick={ekspor} disabled={usulan.baris.length === 0}>Ekspor Excel</button>
  </div>

  <div class="card kepala" oninput={ubah}>
    <div class="isian">
      <label style="flex:0 0 90px;"><span>Nomor</span><input class="input" bind:value={usulan.nomor} placeholder="mis. 9" /></label>
      <label style="flex:1;"><span>Isi usulan</span><input class="input" bind:value={usulan.judul} placeholder="mis. JKN Perangkat Desa" /></label>
      <label class="centang"><input type="checkbox" bind:checked={usulan.diajukan} onchange={tandaiDiajukan} /> Sudah diajukan</label>
    </div>
    <div class="kecil redup" style="margin-top:8px;">Nama file: {namaBerkas(usulan, tahun.tahun)}</div>
    {#if ubahPengusul || pengusulKosong}
      <div class="isian" style="margin-top:12px;">
        <label style="flex:1;"><span>Nama pengusul</span><input class="input" bind:value={usulan.nama} onfocus={() => ubahPengusul = true} /></label>
        <label style="flex:1;"><span>Jabatan</span><input class="input" bind:value={usulan.jabatan} onfocus={() => ubahPengusul = true} /></label>
        <label style="flex:1.4;"><span>Nama OPD</span><input class="input" bind:value={usulan.opd} onfocus={() => ubahPengusul = true} /></label>
        <label style="flex:0 0 100px;"><span>Singkatan</span><input class="input" bind:value={usulan.singkatan} onfocus={() => ubahPengusul = true} /></label>
      </div>
    {:else}
      <div class="kecil redup" style="margin-top:4px;">
        Pengusul: {usulan.nama}, {usulan.jabatan}, {usulan.opd}
        <button class="tautan" onclick={() => ubahPengusul = true}>Ubah</button>
      </div>
    {/if}
  </div>

  <div class="baris-atas" style="margin-top:20px;">
    <strong>{usulan.baris.length} item</strong>
    {#if usulan.diajukan}<span class="kecil redup">{terbit} sudah terbit, {usulan.baris.length - terbit} menunggu di <a href="/ssh?sumber=rencana" style="color:var(--accent);">SHS Rencana</a></span>{/if}
    {#if belumLengkap > 0}<span class="kurang kecil">{belumLengkap} belum lengkap</span>{/if}
    <span style="flex:1;"></span>
    {#if adaTerbit}<button class="btn btn-secondary" onclick={bukaKode}>Kirim kode ke bidang</button>{/if}
    <button class="btn btn-ghost" onclick={tambahKosong}>Tambah sendiri</button>
    <button class="btn btn-secondary" onclick={bukaCalon}>Ambil dari rincian</button>
  </div>

  {#if usulan.baris.length === 0}
    <div class="card kosong">
      <p>Ambil item dari rincian belanja yang harganya belum ada di SHS resmi, atau tambah sendiri.</p>
    </div>
  {/if}

  {#each usulan.baris as b, i (b.unik)}
    {@const kurang = kekurangan(b)}
    {@const resmi = statusResmi(b)}
    {@const catatan = catatanKode(b)}
    {@const buka = terbuka[b.unik] ?? (kurang.length > 0 && resmi.apa !== "ada" && resmi.apa !== "dipilih")}
    <div class="card item" oninput={() => { terbuka[b.unik] = true; ubah(); }}>
      <button type="button" class="ringkas-item" aria-expanded={buka} onclick={() => terbuka[b.unik] = !buka}>
        <span class="redup">{buka ? "▾" : "▸"}</span>
        <span class="nomor">{i + 1}</span>
        <strong>{b.uraian || "Item baru"}{#if b.spesifikasi && b.spesifikasi !== "-"}<span class="redup"> {b.spesifikasi}</span>{/if}</strong>
        {#if kurang.length && resmi.apa !== "ada" && resmi.apa !== "dipilih"}<span class="kecil kurang">Belum lengkap</span>{/if}
        <span class="harga">{b.harga === null ? "" : formatRp(b.harga)}{b.satuan ? ` / ${b.satuan}` : ""}</span>
      </button>
      {#if buka}
      <div class="isian">
        <span class="nomor">{i + 1}</span>
        <label style="flex:2.2;"><span>Uraian</span><textarea class="input" rows="2" bind:value={b.uraian} onkeydown={tanpaBarisBaru}></textarea></label>
        <label style="flex:1.2;"><span>Spesifikasi</span><textarea class="input" rows="2" bind:value={b.spesifikasi} onkeydown={tanpaBarisBaru}></textarea></label>
        <label style="flex:0 0 130px;"><span>Satuan</span><input class="input" list="daftar-satuan" bind:value={b.satuan} /></label>
        <label style="flex:0 0 160px;"><span>Harga</span>
          <InputRupiah bind:value={() => b.harga === null ? "" : String(b.harga), v => b.harga = v === "" ? null : Number(v)} />
        </label>
      </div>
      <div class="isian bawah">
        <span class="nomor"></span>
        <div style="flex:1; min-width:0;">
          <span class="judul-isian">Rekening</span>
          <button type="button" class="input pilih" onclick={() => memilihKode = { baris: b, apa: "rekening" }}>
            {#if b.rekening}<span class="kode">{b.rekening}</span>{:else}<span class="redup">Pilih rekening</span>{/if}
          </button>
          {#if b.rekening}<div class="kecil nama">{cariNama(b.rekening, $kamusRekening).nama ?? "(nama belum ada)"}</div>{/if}
          {#if b.rekening2}
            <div class="kecil nama">
              <button type="button" class="tautan" style="margin:0;" onclick={() => memilihKode = { baris: b, apa: "rekening2" }}>Rekening 2:</button>
              <span class="kode">{b.rekening2}</span> {cariNama(b.rekening2, $kamusRekening).nama ?? ""}
              <button type="button" class="tautan" onclick={() => { b.rekening2 = ""; ubah(); }}>Hapus</button>
            </div>
          {:else if b.rekening}
            <button type="button" class="tautan kecil" style="margin:4px 0 0;" onclick={() => memilihKode = { baris: b, apa: "rekening2" }}>+ Rekening 2</button>
          {/if}
        </div>
        <div style="flex:1; min-width:0;">
          <span class="judul-isian">Kode kelompok aset</span>
          <button type="button" class="input pilih" onclick={() => memilihKode = { baris: b, apa: "kode" }}>
            {#if b.kode}<span class="kode">{b.kode}</span>{:else}<span class="redup">Pilih kelompok</span>{/if}
          </button>
          {#if b.kode}<div class="kecil nama">{rujukan.cari(b.kode)?.uraian ?? "(tidak ada di daftar kodefikasi)"}</div>{/if}
          {#if catatan}<div class="kecil kurang">{catatan}</div>{/if}
        </div>
        <label style="flex:0 0 120px;"><span>Jenis</span>
          <select class="input" bind:value={b.kelompok} onchange={ubah}>
            <option value="">Pilih</option>
            {#each Object.entries(NOMOR_KELOMPOK) as [jenis, n]}<option value={jenis}>{n} {jenis}</option>{/each}
          </select>
        </label>
        <button type="button" class="btn btn-ghost hapus" aria-label="Hapus item {i + 1}" onclick={() => { usulan.baris.splice(i, 1); ubah(); }}>Hapus</button>
      </div>
      {#if resmi.apa === "ada"}
        <div class="kecil status resmi">{usulan.diajukan ? "Disetujui, sudah terbit di SHS resmi" : "Harga ini sudah ada di SHS resmi dengan kelompok yang sama, jadi tidak perlu diajukan lagi"}. Kode SHS: {resmi.resmi.map(h => h.kode).join(", ")}</div>
      {:else if resmi.apa === "dipilih" && b.pasangan}
        <div class="kecil status resmi">Disetujui, memakai SHS resmi {b.pasangan.uraian}, {formatRp(b.pasangan.harga)}. Kode SHS: {b.pasangan.kode}
          <button type="button" class="tautan" onclick={() => pilihTerbit(b, null)}>Batalkan</button></div>
      {:else if resmi.apa === "berbeda"}
        <div class="kecil status kurang">Sudah terbit dengan harga berbeda: {resmi.resmi.map(h => `${formatRp(h.harga)}, kode SHS ${h.kode}`).join("; ")}. Anda mengusulkan {b.harga === null ? "tanpa harga" : formatRp(b.harga)}.
          <a class="tautan" href="/ssh">Lihat pengaruhnya ke rincian</a></div>
      {:else if resmi.apa === "kelompok"}
        <div class="kecil status kurang">
          {#each resmi.resmi as h (h.id)}
            <div>{h.baru && usulan.diajukan ? "Baru terbit di kelompok lain" : "Sudah ada di SHS resmi, tetapi di kelompok lain"}: {namaKelompok(h.kelompok)}, {formatRp(h.harga)}, kode SHS {h.kode}.
              {#if usulan.diajukan}<button type="button" class="tautan" onclick={() => pilihTerbit(b, h.id)}>Pakai yang ini</button>{/if}</div>
          {/each}
          {usulan.diajukan ? "Kalau kelompok itu salah, biarkan saja. Usulan ini tetap menunggu." : "Usulan ini tetap diperlukan kalau kelompok itu salah."}
        </div>
      {:else if resmi.apa === "lama"}
        <div class="kecil status redup">{usulan.diajukan ? "Menunggu. " : ""}Harga di SHS resmi masih {[...new Set(resmi.resmi.map(h => h.harga))].map(formatRp).join(", ")}.</div>
      {:else if usulan.diajukan}
        <div class="kecil status redup">Menunggu terbit di SHS resmi. Kalau terbit dengan uraian lain, <a class="tautan" style="margin:0;" href="/anggaran/petakan">pasangkan sendiri</a>.</div>
      {/if}
      {#if resmi.apa !== "ada" && resmi.apa !== "dipilih" && kurang.length > 0}<div class="kecil status kurang">Belum lengkap: {kurang.join(", ")}{#if b.rekening && !REKENING_SIPD.test(b.rekening)} (rekening harus berformat SIPD){/if}</div>{/if}
      <KertasKerja bind:baris={usulan.baris[i]} bind:usulan={daftar[daftar.indexOf(usulan)]} tahunId={tahun.id} {namaKelompok} onubah={ubah} />
      {/if}
    </div>
  {/each}
{/if}

<PilihKode
  open={memilihKode?.apa === "rekening" || memilihKode?.apa === "rekening2"} judul="Pilih rekening" daftar={rekening}
  onpilih={pilihKode} onclose={() => memilihKode = null} />
<PilihKode
  open={memilihKode?.apa === "kode"} judul="Pilih kode kelompok aset" daftar={rujukan.daftar}
  saran={memilihKode ? saranKode(memilihKode.baris) : []}
  keterangan={memilihKode ? `Untuk: ${memilihKode.baris.uraian || "item baru"}. Saran dari SHS resmi dan usulan lain perlu dicek dulu, karena bisa saja salah kelompok.` : ""}
  onpilih={pilihKode} onclose={() => memilihKode = null} />

{#if kodeTerbit && tahun && dipilih !== null}
  <KirimKodeShs kode={kodeTerbit} tahun={tahun.tahun} usulan={daftar.map(u => ({ id: u.id, judul: judulUsulan(u) }))} dibuka={dipilih} onclose={() => kodeTerbit = null} />
{/if}

<Modal open={mengambil} judul="Item yang harganya belum ada di SHS resmi" lebar={940} onclose={() => mengambil = false}>
  {#if !adaResmi}<p class="kecil kurang" style="margin-bottom:10px;">SHS resmi {tahun?.tahun} belum diimpor, jadi semua item tampil di sini.</p>{/if}
  <div class="baris-atas">
    <input class="input" style="flex:1;" aria-label="Cari item" placeholder="Cari uraian, rekening, atau sub kegiatan" bind:value={kata} />
    <select class="input" style="width:210px;" aria-label="Saring" bind:value={jenisCalon}>
      <option value="semua">Semua ({calon.length})</option>
      <option value="belum">Belum ada di SHS ({calon.filter(c => c.harga_resmi.length === 0).length})</option>
      <option value="beda">Harganya berbeda ({calon.filter(c => c.harga_resmi.length > 0).length})</option>
    </select>
  </div>
  <div class="calon">
    {#each calonTampil as { c, i } (i)}
      <label class="baris-calon">
        <input type="checkbox" bind:checked={centang[i]} />
        <span style="flex:1; min-width:0;">
          {c.uraian}{#if c.spesifikasi && c.spesifikasi !== "-"}<span class="redup"> · {c.spesifikasi}</span>{/if}
          <span class="kecil redup" style="display:block;">
            <span class="kode">{c.rekening}</span> {cariNama(c.rekening, $kamusRekening).nama ?? ""} · {c.sub.length === 1 ? c.sub[0] : `${c.sub.length} sub kegiatan`}
          </span>
          {#if c.sudah_diusulkan}<span class="kecil resmi">Sudah ada di usulan</span>{/if}
        </span>
        <span class="harga">
          {formatRp(c.harga)}<span class="kecil redup" style="display:block;">/ {c.satuan}</span>
          {#if c.harga_resmi.length}<span class="kecil kurang" style="display:block;">SHS: {[...new Set(c.harga_resmi.map(h => h.harga))].map(formatRp).join(", ")}</span>{/if}
        </span>
      </label>
    {:else}
      <p class="redup" style="padding:20px; text-align:center;">{calon.length ? "Tidak ada yang cocok dengan pencarian ini." : "Semua harga item sudah ada di SHS resmi."}</p>
    {/each}
  </div>
  <div class="baris-atas" style="margin:14px 0 0;">
    <button class="btn btn-primary" onclick={ambil} disabled={jumlahCentang === 0}>Masukkan {jumlahCentang || ""} item</button>
    <button class="btn btn-ghost" onclick={() => mengambil = false}>Batal</button>
  </div>
</Modal>

<style>
  .redup { color: var(--text-2); }
  .kecil { font-size: 12px; }
  .kurang { color: var(--warning); }
  .resmi { color: var(--success); }
  .kosong { padding: 40px; text-align: center; font-size: 13px; color: var(--text-2); }
  .kosong p + :global(*) { margin-top: 16px; }
  .baris-atas { display: flex; align-items: center; gap: 10px; margin-bottom: 12px; }
  .kepala, .item { padding: 14px 16px; }
  .item { margin-bottom: 8px; }
  .item .isian:not(.bawah) { margin-top: 14px; }
  .ringkas-item { display: flex; align-items: baseline; gap: 10px; width: 100%; padding: 0; border: none; background: none; color: var(--text); font: inherit; font-size: 13px; text-align: left; cursor: pointer; }
  .ringkas-item strong { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ringkas-item strong .redup { font-weight: 400; }
  .ringkas-item .nomor { padding: 0; }
  .isian { display: flex; gap: 12px; align-items: flex-end; }
  .item textarea { display: block; resize: none; line-height: 1.45; }
  .item .isian:not(.bawah) { align-items: flex-start; }
  .item .isian:not(.bawah) .nomor { padding-top: 24px; }
  .isian.bawah { margin-top: 10px; align-items: flex-start; }
  .isian label { min-width: 0; }
  .isian label > span, .judul-isian { display: block; margin-bottom: 4px; font-size: 12px; color: var(--text-2); }
  .isian .centang { display: flex; align-items: center; gap: 8px; padding-bottom: 8px; font-size: 13px; white-space: nowrap; }
  .nomor { flex: 0 0 20px; padding-bottom: 8px; font-size: 13px; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .pilih { display: block; text-align: left; cursor: pointer; }
  .kode { font-family: monospace; font-size: 12px; }
  .nama { margin-top: 4px; line-height: 1.4; }
  .hapus { margin-top: 22px; }
  .status { margin: 10px 0 0 32px; }
  .tautan { background: none; border: none; padding: 0; margin-left: 6px; font: inherit; color: var(--accent); cursor: pointer; }
  .calon { max-height: 52vh; overflow-y: auto; border: 1px solid var(--border); border-radius: 6px; }
  .baris-calon { display: flex; gap: 12px; align-items: flex-start; padding: 9px 12px; font-size: 13px; border-bottom: 1px solid var(--border); cursor: pointer; }
  .baris-calon:last-child { border-bottom: none; }
  .baris-calon:hover { background: var(--surface-2); }
  .baris-calon input { margin-top: 4px; }
  .harga { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
</style>
