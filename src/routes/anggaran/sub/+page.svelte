<script lang="ts">
  import { jalur, namaJalur } from "$lib/stores/jalur";
  import { tanya } from "$lib/stores/confirm";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import type { Rekam } from "$lib/stores/ruang-kerja";
  import type { Penetapan } from "$lib/tag";
  import Modal from "$lib/components/Modal.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import { daftarSub, type SaringanSub } from "$lib/stores/daftar-sub.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import SelisihShs from "$lib/components/SelisihShs.svelte";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran { id: number; tahun_anggaran_id: number; tahap: string; }
  interface AnggaranSubKegiatan {
    id: number;
    anggaran_id: number;
    master_sub_kegiatan_id: number;
    pagu: number;
    sumber_dana_id: number | null;
    lokasi: string | null;
    waktu_pelaksanaan: string | null;
    keluaran: string | null;
    target_keluaran: string | null;
    bebas_shs: boolean;
  }
  interface RingkasanSub {
    anggaran_sub_kegiatan_id: number;
    kode: string;
    uraian: string;
    total_rincian: number;
    total_realisasi: number;
    jumlah_item: number;
    item_belum_resmi: number;
  }
  interface MasterSubKegiatan { id: number; kode: string; uraian: string; aktif: boolean; master_kegiatan_id: number; kinerja: string | null; indikator: string | null; satuan: string | null; }
  type Sumber =
    | { jenis: "sekarang"; anggaran_id: number }
    | { jenis: "rekam"; id: number }
    | { jenis: "penetapan"; id: number };
  interface PilihanSumber { kunci: string; label: string; sumber: Sumber; bisa: boolean; }
  interface GrupSumber { tahun: number; pilihan: PilihanSumber[]; }
  interface SubPratinjau {
    master_sub_kegiatan_id: number; kode: string; uraian: string;
    pagu: number; total_rincian: number; jumlah_item: number;
    sudah_ada: boolean; sudah_berisi: boolean;
  }
  interface HasilSalin {
    sub_disalin: number; sub_dilewati: string[];
    item_disalin: number; item_harga_berubah: number; item_tanpa_shs: number;
  }

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let semuaTahun = $state<TahunAnggaran[]>([]);
  let anggaran = $state<Anggaran | null>(null);
  let askList = $state<AnggaranSubKegiatan[]>([]);
  let selisihShs = $state<SelisihShs>();
  // Ancer-ancer hanya untuk tahap sebelum RKA
  let tahapAwal = $state(false);
  let ringkasan = $state<Record<number, RingkasanSub>>({});
  let mskAktif = $state<MasterSubKegiatan[]>([]);
  let loading = $state(true);
  let submitting = $state(false);
  let showForm = $state(false);
  let formMskId = $state<number | null>(null);
  let formPagu = $state("");
  let formTarget = $state("");
  let cariMsk = $state("");

  onMount(async () => {
    try {
      semuaTahun = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = semuaTahun.find(t => t.aktif) || null;
      if (tahunAktif) {
        anggaran = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahunAktif.id });
        if (anggaran) await muat();
        tahapAwal = (await invoke<{ tahap_awal: boolean }>("get_ancer_ancer", { anggaranId: anggaran.id })).tahap_awal;
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
    // Kembali dari halaman rincian: tampilkan lagi sub kegiatan yang tadi dibuka
    await tick();
    document.getElementById(`sub-${daftarSub.terakhir}`)?.scrollIntoView({ block: "center" });
  });

  async function muat() {
    if (!anggaran) return;
    const [asks, ringk, msk] = await Promise.all([
      invoke<AnggaranSubKegiatan[]>("get_anggaran_sub_kegiatan", { anggaranId: anggaran.id }),
      invoke<RingkasanSub[]>("get_ringkasan_sub_kegiatan", { anggaranId: anggaran.id }),
      invoke<MasterSubKegiatan[]>("get_master_sub_kegiatan_aktif"),
    ]);
    ringkasan = Object.fromEntries(ringk.map(r => [r.anggaran_sub_kegiatan_id, r]));
    // Urutkan sesuai kode sub kegiatan
    askList = [...asks].sort((a, b) => (ringkasan[a.id]?.kode ?? "").localeCompare(ringkasan[b.id]?.kode ?? ""));
    mskAktif = msk;
    selisihShs?.muat();
  }

  let mskBelumDitambah = $derived(
    mskAktif.filter(m => !askList.some(a => a.master_sub_kegiatan_id === m.id))
  );
  let totalPagu = $derived(askList.reduce((s, a) => s + a.pagu, 0));
  let totalRincian = $derived(askList.reduce((s, a) => s + (ringkasan[a.id]?.total_rincian ?? 0), 0));

  const lebihPagu = (a: AnggaranSubKegiatan) => (ringkasan[a.id]?.total_rincian ?? 0) > a.pagu + 0.5;
  const adaSisa = (a: AnggaranSubKegiatan) => a.pagu > (ringkasan[a.id]?.total_rincian ?? 0) + 0.5;
  const belumShs = (a: AnggaranSubKegiatan) => !a.bebas_shs && (ringkasan[a.id]?.item_belum_resmi ?? 0) > 0;
  const SARINGAN: { kunci: SaringanSub; label: string; cocok: (a: AnggaranSubKegiatan) => boolean }[] = [
    { kunci: "semua", label: "Semua", cocok: () => true },
    { kunci: "lebih", label: "Melebihi pagu", cocok: lebihPagu },
    { kunci: "sisa", label: "Ada sisa pagu", cocok: adaSisa },
    { kunci: "shs", label: "Ada item belum SHS resmi", cocok: belumShs },
  ];
  let subTampil = $derived.by(() => {
    const kata = daftarSub.cari.toLowerCase().split(/\s+/).filter(Boolean);
    const cocok = SARINGAN.find(s => s.kunci === daftarSub.saring)!.cocok;
    return askList.filter(a => {
      const j = jalurSub(a);
      const teks = `${ringkasan[a.id]?.kode ?? ""} ${ringkasan[a.id]?.uraian ?? ""} ${j?.program.nama ?? ""} ${j?.kegiatan.nama ?? ""}`.toLowerCase();
      return cocok(a) && kata.every(k => teks.includes(k));
    });
  });

  const jalurSub = (a: AnggaranSubKegiatan) => jalur($namaJalur, ringkasan[a.id]?.kode);
  function kelompokkan(daftar: AnggaranSubKegiatan[], tingkat: "program" | "kegiatan") {
    const grup = new Map<string, { kode: string; nama: string; pagu: number; rincian: number; isi: AnggaranSubKegiatan[] }>();
    for (const a of daftar) {
      const { kode, nama } = jalurSub(a)?.[tingkat] ?? { kode: "", nama: "Tanpa program" };
      const g = grup.get(kode) ?? { kode, nama, pagu: 0, rincian: 0, isi: [] };
      g.pagu += a.pagu;
      g.rincian += ringkasan[a.id]?.total_rincian ?? 0;
      g.isi.push(a);
      grup.set(kode, g);
    }
    return [...grup.values()];
  }
  let perProgram = $derived(kelompokkan(subTampil, "program").map(p => ({ ...p, kegiatan: kelompokkan(p.isi, "kegiatan") })));

  // Tombol sebelumnya dan berikutnya di halaman rincian mengikuti daftar yang sedang disaring
  $effect(() => {
    if (loading) return;
    const semua = subTampil.length === askList.length;
    const label = daftarSub.saring === "semua" ? "hasil pencarian" : SARINGAN.find(s => s.kunci === daftarSub.saring)!.label.toLowerCase();
    daftarSub.saringan = semua ? null : { label, kode: subTampil.map(a => ringkasan[a.id]?.kode ?? "") };
  });

  let mskTersaring = $derived.by(() => {
    const kata = cariMsk.toLowerCase().split(/\s+/).filter(Boolean);
    return mskBelumDitambah.filter(m => {
      const teks = `${m.kode} ${m.uraian}`.toLowerCase();
      return m.id === formMskId || kata.every(k => teks.includes(k));
    });
  });
  let mskDipilih = $derived(mskAktif.find(m => m.id === formMskId));

  async function tambah() {
    if (!anggaran || !formMskId) return;
    const target = String(formTarget ?? "").trim();
    submitting = true;
    try {
      await invoke("tambah_anggaran_sub_kegiatan", {
        input: {
          anggaran_id: anggaran.id,
          master_sub_kegiatan_id: formMskId,
          pagu: parseFloat(formPagu) || 0,
          keluaran: mskDipilih?.indikator ?? null,
          target_keluaran: target ? `${target} ${mskDipilih?.satuan ?? ""}`.trim() : null,
        }
      });
      formMskId = null; formPagu = ""; formTarget = ""; cariMsk = ""; showForm = false;
      await muat();
      toast.success("Sub kegiatan ditambahkan");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  interface HasilImporPagu {
    baru: number;
    sama: number;
    total_file: number;
    perbedaan: { kode: string; kolom: string; lama: string; baru: string }[];
    di_luar_file: string[];
  }

  let imporPath = $state("");
  let pratinjauImpor = $state<HasilImporPagu | null>(null);
  let imporTimpa = $state(false);

  async function pilihFilePagu() {
    if (!anggaran) return;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({ filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (typeof path !== "string") return;
      pratinjauImpor = await invoke<HasilImporPagu>("periksa_impor_pagu", { anggaranId: anggaran.id, filePath: path });
      imporPath = path;
      imporTimpa = false;
    } catch(e) { toast.error(String(e), 10000); }
  }

  async function imporPagu() {
    if (!anggaran) return;
    submitting = true;
    try {
      const h = await invoke<HasilImporPagu>("impor_pagu", { anggaranId: anggaran.id, filePath: imporPath, timpa: imporTimpa });
      pratinjauImpor = null;
      await muat();
      toast.success(`Impor selesai: ${h.baru} sub kegiatan baru`);
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  interface HasilImporRincian {
    total_file: number; item_file: number;
    sub_baru: number; sub_diisi: number; item_masuk: number;
    sudah_berisi: string[]; terkunci: string[];
    beda_pagu: { kode: string; pagu: number; rincian: number }[];
    rekening_baru: string[]; sumber_dana_baru: string[];
    item_tertaut_shs: number;
    uji_coba: string | null;
  }

  let rincianPath = $state("");
  let pratinjauRincian = $state<HasilImporRincian | null>(null);
  let rincianTimpa = $state(false);

  async function periksaRincian() {
    if (!anggaran) return;
    submitting = true;
    try {
      pratinjauRincian = await invoke<HasilImporRincian>("periksa_impor_rincian", { anggaranId: anggaran.id, filePath: rincianPath, timpa: rincianTimpa });
    } catch(e) { pratinjauRincian = null; toast.error(String(e), 10000); }
    finally { submitting = false; }
  }

  async function pilihFileRincian() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({ filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (typeof path !== "string") return;
      rincianPath = path;
      rincianTimpa = false;
      await periksaRincian();
    } catch(e) { toast.error(String(e), 10000); }
  }

  async function imporRincian() {
    if (!anggaran) return;
    submitting = true;
    try {
      const h = await invoke<HasilImporRincian>("impor_rincian", { anggaranId: anggaran.id, filePath: rincianPath, timpa: rincianTimpa });
      pratinjauRincian = null;
      await muat();
      toast.success(`${h.sub_diisi} sub kegiatan · ${h.item_masuk} item masuk dan direkam`);
    } catch(e) { toast.error(String(e), 10000); }
    finally { submitting = false; }
  }

  // ─── Edit pagu inline
  let editPaguId = $state<number | null>(null);
  let editPaguNilai = $state("");

  function mulaiEditPagu(ask: AnggaranSubKegiatan) {
    editPaguId = ask.id;
    editPaguNilai = String(ask.pagu);
  }

  async function simpanPagu(ask: AnggaranSubKegiatan) {
    const pagu = parseFloat(editPaguNilai);
    if (isNaN(pagu) || pagu < 0) { toast.error("Pagu tidak valid"); return; }
    submitting = true;
    try {
      // Command meng-update semua kolom, jadi kirim ulang nilai yang sudah ada
      await invoke("update_anggaran_sub_kegiatan", {
        id: ask.id, pagu,
        sumberDanaId: ask.sumber_dana_id, lokasi: ask.lokasi,
        waktuPelaksanaan: ask.waktu_pelaksanaan, keluaran: ask.keluaran, targetKeluaran: ask.target_keluaran,
      });
      editPaguId = null;
      await muat();
      toast.success("Pagu diperbarui");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapus(ask: AnggaranSubKegiatan) {
    const r = ringkasan[ask.id];
    const isi = r?.jumlah_item ? ` beserta ${r.jumlah_item} item di dalamnya` : "";
    if (!(await tanya(`Hapus "${r?.uraian ?? "sub kegiatan ini"}"${isi} dari anggaran?`))) return;
    try {
      await invoke("hapus_anggaran_sub_kegiatan", { id: ask.id });
      await muat();
      toast.success("Sub kegiatan dihapus");
    } catch(e) { toast.error(String(e)); }
  }

  // ─── Salin dari tahun lain
  let showSalin = $state(false);
  let grupSumber = $state<GrupSumber[]>([]);
  let kunciSumber = $state("");
  let pratinjau = $state<{ label: string; penuh: boolean; sub_kegiatan: SubPratinjau[] } | null>(null);
  let dipilih = $state<Set<number>>(new Set());
  let salinPagu = $state(true);
  let sesuaikanHarga = $state(true);
  let memuatSalin = $state(false);
  let hasilSalin = $state<HasilSalin | null>(null);


  async function bukaSalin() {
    if (!anggaran || !tahunAktif) return;
    showSalin = true;
    hasilSalin = null;
    pratinjau = null;
    memuatSalin = true;
    try {
      const grup: GrupSumber[] = [];
      // Tahun terbaru dulu, tanpa tahun aktif
      for (const t of [...semuaTahun].filter(t => t.id !== tahunAktif!.id).sort((a, b) => b.tahun - a.tahun)) {
        const ang = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: t.id });
        const [pen, rek] = await Promise.all([
          invoke<Penetapan[]>("get_penetapan", { anggaranId: ang.id }),
          invoke<Rekam[]>("get_rekam", { anggaranId: ang.id }),
        ]);
        const pilihan: PilihanSumber[] = [];
        for (const p of [...pen].reverse()) {
          const nama = `${p.nama}${p.nomor ? " " + p.nomor : ""}`;
          pilihan.push({
            kunci: `p${p.id}`, sumber: { jenis: "penetapan", id: p.id }, bisa: p.sampai_item,
            label: `${nama} — ${p.tanggal || formatWaktu(p.created_at)}${!p.sampai_item ? " (format lama, tidak bisa disalin)" : ""}`,
          });
        }
        pilihan.push({ kunci: `s${ang.id}`, label: `Kondisi terakhir ${t.tahun}`, sumber: { jenis: "sekarang", anggaran_id: ang.id }, bisa: true });
        for (const r of rek.filter(r => !pen.some(p => p.rekam_id === r.id))) {
          pilihan.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan ?? "(tanpa pesan)"} — ${formatWaktu(r.created_at)}`, sumber: { jenis: "rekam", id: r.id }, bisa: true });
        }
        grup.push({ tahun: t.tahun, pilihan });
      }
      grupSumber = grup;
      // Default: penetapan terakhir yang bisa disalin dari tahun terdekat, atau kondisi terakhirnya
      const awal = grup[0]?.pilihan.find(p => p.bisa);
      kunciSumber = awal?.kunci ?? "";
      if (awal) await muatPratinjau();
    } catch(e) { toast.error(String(e)); }
    finally { memuatSalin = false; }
  }

  function cariPilihan(kunci: string) {
    for (const g of grupSumber) for (const p of g.pilihan) if (p.kunci === kunci) return p;
    return undefined;
  }

  async function muatPratinjau() {
    const p = cariPilihan(kunciSumber);
    if (!p || !anggaran) return;
    memuatSalin = true;
    try {
      pratinjau = await invoke("pratinjau_salin", { sumber: p.sumber, anggaranTujuanId: anggaran.id });
      // Centang otomatis yang berisi dan belum terisi di tahun ini
      dipilih = new Set(pratinjau!.sub_kegiatan.filter(s => !s.sudah_berisi && s.jumlah_item > 0).map(s => s.master_sub_kegiatan_id));
    } catch(e) { toast.error(String(e)); }
    finally { memuatSalin = false; }
  }

  function toggleSub(id: number) {
    const s = new Set(dipilih);
    s.has(id) ? s.delete(id) : s.add(id);
    dipilih = s;
  }

  async function jalankanSalin() {
    const p = cariPilihan(kunciSumber);
    if (!p || !anggaran || dipilih.size === 0) return;
    submitting = true;
    try {
      hasilSalin = await invoke<HasilSalin>("salin_anggaran", {
        opsi: {
          sumber: p.sumber, anggaran_tujuan_id: anggaran.id,
          master_sub_kegiatan_ids: [...dipilih],
          salin_pagu: salinPagu, sesuaikan_harga: sesuaikanHarga,
        },
      });
      await muat();
      toast.success(`${hasilSalin.sub_disalin} sub kegiatan · ${hasilSalin.item_disalin} item disalin`);
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  let ringkasanPilih = $derived.by(() => {
    if (!pratinjau) return { sub: 0, item: 0, total: 0 };
    const s = pratinjau.sub_kegiatan.filter(x => dipilih.has(x.master_sub_kegiatan_id));
    return { sub: s.length, item: s.reduce((a, x) => a + x.jumlah_item, 0), total: s.reduce((a, x) => a + x.total_rincian, 0) };
  });

</script>

{#snippet angka(pagu: number, rincian: number)}
  {@const sisa = pagu - rincian}
  <span class="n">{formatRp(pagu)}</span>
  <span class="n">{formatRp(rincian)}</span>
  {#if sisa < -0.5}<span class="n lebih">lebih {formatRp(-sisa)}</span>
  {:else}<span class="n" class:ada={sisa > 0.5}>{formatRp(Math.max(0, Math.round(sisa)))}</span>{/if}
{/snippet}

<div class="page-header">
  <h2>Rincian Belanja</h2>
  {#if anggaran && askList.length}
    <p style="font-variant-numeric:tabular-nums;">
      <strong style="color:var(--text);">{formatRp(totalRincian)}</strong> dirinci dari pagu {formatRp(totalPagu)},
      {#if Math.abs(totalPagu - totalRincian) >= 1}
        <span style="{totalRincian > totalPagu ? 'color:var(--danger); font-weight:600;' : ''}">{totalRincian > totalPagu ? "melebihi" : "sisa"} {formatRp(Math.abs(totalPagu - totalRincian))}</span>
      {:else}tanpa sisa{/if}
    </p>
  {/if}
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif || !anggaran}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  {#if askList.length}
    <div class="saringan">
      <input class="input" type="search" style="width:260px;" aria-label="Cari sub kegiatan di anggaran" bind:value={daftarSub.cari} placeholder="Cari kode, nama, atau kegiatan" />
      {#each SARINGAN as s (s.kunci)}
        {@const jumlah = askList.filter(s.cocok).length}
        {#if jumlah || daftarSub.saring === s.kunci}
          <button class="cip" class:aktif={daftarSub.saring === s.kunci} aria-pressed={daftarSub.saring === s.kunci} onclick={() => daftarSub.saring = s.kunci}>{s.label} <span>{jumlah}</span></button>
        {/if}
      {/each}
      <span style="flex:1;"></span>
      {#if tahapAwal}<a class="btn btn-ghost" style="font-size:12px;" href="/anggaran/sub/ancer-ancer">Ancer-ancer pagu</a>{/if}
      <MenuTombol label="Impor dan salin">
        {#if semuaTahun.length > 1}<button class="pilihan-menu" onclick={bukaSalin}>Salin dari tahun lain</button>{/if}
        <button class="pilihan-menu" onclick={pilihFilePagu}>Impor pagu (CSV)</button>
        <button class="pilihan-menu" onclick={pilihFileRincian}>Impor rincian (CSV)</button>
      </MenuTombol>
      <button onclick={() => showForm = !showForm} class="btn btn-primary" style="font-size:12px;">+ Sub kegiatan</button>
    </div>
  {/if}

  {#if pratinjauImpor}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent); font-size:13px;">
      <div style="font-weight:600; margin-bottom:8px;">Impor ke anggaran {tahunAktif.tahun}, belum ada yang disimpan</div>
      <ul style="margin:0 0 12px; padding-left:18px; color:var(--text-2);">
        <li>Total pagu di file: <strong>{formatRp(pratinjauImpor.total_file)}</strong></li>
        <li>Baru: {pratinjauImpor.baru} sub kegiatan</li>
        <li>Sudah sama: {pratinjauImpor.sama} sub kegiatan</li>
        <li>Pagu atau target yang berbeda dari file: {pratinjauImpor.perbedaan.length}</li>
        {#if pratinjauImpor.di_luar_file.length > 0}
          <li>Ada di anggaran tetapi tidak di file, dibiarkan: {pratinjauImpor.di_luar_file.join(", ")}</li>
        {/if}
      </ul>
      {#if pratinjauImpor.perbedaan.length > 0}
        <div style="max-height:240px; overflow:auto; border:1px solid var(--border); border-radius:6px; margin-bottom:12px;">
          <table style="width:100%; border-collapse:collapse; font-size:12px;">
            <thead>
              <tr style="text-align:left; color:var(--text-3);">
                <th style="padding:6px 10px;">Kode</th><th style="padding:6px 10px;">Kolom</th>
                <th style="padding:6px 10px;">Di Aerarium</th><th style="padding:6px 10px;">Di file</th>
              </tr>
            </thead>
            <tbody>
              {#each pratinjauImpor.perbedaan as p}
                <tr style="border-top:1px solid var(--border);">
                  <td style="padding:6px 10px;">{p.kode}</td><td style="padding:6px 10px;">{p.kolom}</td>
                  <td style="padding:6px 10px;">{p.kolom === "pagu" ? formatRp(Number(p.lama)) : p.lama}</td>
                  <td style="padding:6px 10px;">{p.kolom === "pagu" ? formatRp(Number(p.baru)) : p.baru}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <label style="display:flex; gap:8px; align-items:center; margin-bottom:12px; cursor:pointer;">
          <input type="checkbox" bind:checked={imporTimpa} />
          Ganti yang berbeda dengan isi file
        </label>
      {/if}
      <div style="display:flex; gap:8px;">
        <button class="btn btn-primary" disabled={submitting} onclick={imporPagu}>Impor</button>
        <button class="btn btn-ghost" onclick={() => pratinjauImpor = null}>Batal</button>
      </div>
    </div>
  {/if}

  {#if pratinjauRincian}
    {@const p = pratinjauRincian}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent); font-size:13px;">
      <div style="font-weight:600; margin-bottom:8px;">
        Impor rincian ke {p.uji_coba ? `uji coba "${p.uji_coba}"` : `anggaran ${tahunAktif.tahun}`}, belum ada yang disimpan
      </div>
      <ul style="margin:0 0 12px; padding-left:18px; color:var(--text-2);">
        <li>Isi file: <strong>{formatRp(p.total_file)}</strong> dalam {p.item_file} item</li>
        <li>Akan diisi: {p.sub_diisi} sub kegiatan, {p.item_masuk} item ({p.sub_baru} sub kegiatan baru)</li>
        <li>Item yang cocok dengan SHS: {p.item_tertaut_shs}</li>
        {#if p.rekening_baru.length > 0}<li>Rekening baru di Master Data: {p.rekening_baru.length}</li>{/if}
        {#if p.sumber_dana_baru.length > 0}<li>Sumber dana baru: {p.sumber_dana_baru.join(", ")}</li>{/if}
        {#if p.terkunci.length > 0}<li>Sudah ada realisasi atau terkunci, tidak diubah: {p.terkunci.join(", ")}</li>{/if}
        {#each p.beda_pagu as b}
          <li>{b.kode}: pagu {formatRp(b.pagu)}, rincian {formatRp(b.rincian)}. Pagu tidak diubah.</li>
        {/each}
      </ul>
      {#if p.sudah_berisi.length > 0}
        <label style="display:flex; gap:8px; align-items:center; margin-bottom:12px; cursor:pointer;">
          <input type="checkbox" bind:checked={rincianTimpa} disabled={submitting} onchange={periksaRincian} />
          Ganti rincian {p.sudah_berisi.length} sub kegiatan yang sudah berisi
        </label>
      {/if}
      <div style="display:flex; gap:8px;">
        <button class="btn btn-primary" disabled={submitting || p.sub_diisi === 0} onclick={imporRincian}>Impor</button>
        <button class="btn btn-ghost" onclick={() => pratinjauRincian = null}>Batal</button>
      </div>
    </div>
  {/if}

  {#if showForm}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent);">
      <div style="font-size:12px; font-weight:600; margin-bottom:12px;">Tambah Sub Kegiatan</div>
      {#if mskBelumDitambah.length === 0}
        <p style="font-size:12px; color:var(--text-3); margin:0;">Semua sub kegiatan aktif sudah ditambahkan. Tambah di <a href="/master-data">Master Data</a>.</p>
      {:else}
        <div style="display:flex; gap:10px; flex-wrap:wrap; align-items:flex-end;">
          <div style="flex:2; min-width:240px;">
            <label for="f-msk" class="label" style="display:block; margin-bottom:4px;">Sub Kegiatan</label>
            <input class="input" style="margin-bottom:6px;" aria-label="Cari sub kegiatan" bind:value={cariMsk} placeholder="Cari kode atau nama..." />
            <select id="f-msk" class="input" bind:value={formMskId}>
              <option value={null}>Pilih sub kegiatan...</option>
              {#each mskTersaring as m (m.id)}
                <option value={m.id}>{m.kode} — {m.uraian}</option>
              {/each}
            </select>
          </div>
          <div style="flex:0 0 180px;">
            <label for="f-pagu" class="label" style="display:block; margin-bottom:4px;">Pagu (Rp)</label>
            <InputRupiah id="f-pagu" bind:value={formPagu} placeholder="0"
              onkeydown={(e) => { if (e.key === 'Enter') tambah(); }} />
          </div>
          <div style="flex:0 0 180px;">
            <div class="label" style="margin-bottom:4px;">Target{mskDipilih?.satuan ? ` (${mskDipilih.satuan})` : ""}</div>
            <input class="input" type="number" min="0" step="any" bind:value={formTarget} placeholder="Boleh dikosongkan" />
          </div>
          <div style="display:flex; gap:8px;">
            <button onclick={tambah} disabled={submitting || !formMskId} class="btn btn-primary">Simpan</button>
            <button onclick={() => showForm = false} class="btn btn-ghost">Batal</button>
          </div>
        </div>
        {#if mskDipilih?.kinerja || mskDipilih?.indikator}
          <div style="margin-top:12px; font-size:12px; color:var(--text-2); display:grid; grid-template-columns:max-content 1fr; gap:4px 12px;">
            <span style="color:var(--text-3);">Kinerja</span><span>{mskDipilih.kinerja ?? "—"}</span>
            <span style="color:var(--text-3);">Indikator</span><span>{mskDipilih.indikator ?? "—"}</span>
            <span style="color:var(--text-3);">Satuan</span><span>{mskDipilih.satuan ?? "—"}</span>
          </div>
        {/if}
      {/if}
    </div>
  {/if}

  {#if anggaran}<SelisihShs bind:this={selisihShs} anggaranId={anggaran.id} onterapkan={muat} />{/if}

  {#if askList.length === 0}
    <div class="card" style="padding:48px; text-align:center;">
      <p style="font-size:13px; color:var(--text-3); margin-bottom:16px;">Belum ada sub kegiatan di tahun {tahunAktif.tahun}.</p>
      <div style="display:flex; gap:8px; justify-content:center;">
        {#if semuaTahun.length > 1}
          <button onclick={bukaSalin} class="btn btn-primary">Salin dari tahun lain</button>
        {/if}
        <button onclick={() => showForm = true} class="btn btn-ghost">+ Tambah manual</button>
      </div>
    </div>
  {:else}
    {#if subTampil.length === 0}
      <div class="card" style="padding:32px; text-align:center; font-size:13px; color:var(--text-2);">
        <p style="margin-bottom:12px;">Tidak ada sub kegiatan yang cocok.</p>
        <button class="btn btn-ghost" onclick={() => { daftarSub.cari = ""; daftarSub.saring = "semua"; }}>Tampilkan semua</button>
      </div>
    {/if}
    {#if subTampil.length}
      <div class="kolom judul"><span>Sub kegiatan</span><span>Pagu</span><span>Rincian</span><span>Sisa</span><span></span></div>
    {/if}
    {#each perProgram as p (p.kode)}
      <section class="card program">
        <div class="kolom kepala-program"><h3>{p.nama} <span class="kode">{p.kode}</span></h3>{@render angka(p.pagu, p.rincian)}<span></span></div>
        {#each p.kegiatan as k (k.kode)}
        <div class="kolom kepala-kegiatan"><h4>{k.nama} <span class="kode">{k.kode}</span></h4>{@render angka(k.pagu, k.rincian)}<span></span></div>
        {#each k.isi as ask (ask.id)}
          {@const r = ringkasan[ask.id]}
          {@const rincian = r?.total_rincian ?? 0}
          <div class="kolom sub" class:terakhir={daftarSub.terakhir === ask.id} id="sub-{ask.id}">
            <a href="/anggaran/sub/{ask.id}">
              <span class="nama">{r?.uraian ?? "—"}</span>
              <span class="kecil">
                {r?.kode ?? ask.master_sub_kegiatan_id} · {r?.jumlah_item ?? 0} item{ask.bebas_shs ? ", tanpa SHS" : ""}{r?.total_realisasi ? `, realisasi ${formatRp(r.total_realisasi)}` : ""}
                {#if belumShs(ask)}<span class="perlu">· {r.item_belum_resmi} belum SHS resmi</span>{/if}
              </span>
            </a>
            {#if editPaguId === ask.id}
              <div class="ubah-pagu">
                <InputRupiah
                  aria-label="Pagu" autofocus
                  bind:value={editPaguNilai}
                  onkeydown={(e) => { if (e.key === 'Enter') simpanPagu(ask); if (e.key === 'Escape') editPaguId = null; }}
                />
                <button onclick={() => simpanPagu(ask)} disabled={submitting} class="btn btn-primary" style="font-size:12px;">Simpan</button>
                <button onclick={() => editPaguId = null} class="btn btn-ghost" style="font-size:12px;">Batal</button>
              </div>
            {:else}
              {@render angka(ask.pagu, rincian)}
            {/if}
            <MenuTombol ringkas label="Tindakan {r?.uraian ?? 'sub kegiatan'}">
              <button class="pilihan-menu" onclick={() => mulaiEditPagu(ask)}>Ubah pagu</button>
              <a class="pilihan-menu" href="/anggaran/sub/{ask.id}/sipd">Lihat untuk SIPD</a>
              <button class="pilihan-menu bahaya" onclick={() => hapus(ask)}>Hapus sub kegiatan</button>
            </MenuTombol>
          </div>
        {/each}
        {/each}
      </section>
    {/each}
  {/if}
{/if}

<Modal open={showSalin} judul="Salin dari tahun lain" lebar={680} onclose={() => showSalin = false}>
  {#if hasilSalin}
    <div style="font-size:13px; line-height:1.7;">
      <div style="font-size:15px; font-weight:700; margin-bottom:8px;">Selesai disalin</div>
      <div>{hasilSalin.sub_disalin} sub kegiatan · {hasilSalin.item_disalin} item disalin ke tahun {tahunAktif?.tahun}.</div>
      {#if hasilSalin.item_harga_berubah > 0}
        <div>{hasilSalin.item_harga_berubah} item harganya disesuaikan dengan SHS tahun ini.</div>
      {/if}
      {#if hasilSalin.item_tanpa_shs > 0}
        <div style="color:var(--warning);">{hasilSalin.item_tanpa_shs} item tidak menemukan padanan di SHS tahun ini — harganya tetap, periksa ulang.</div>
      {/if}
      {#if hasilSalin.sub_dilewati.length > 0}
        <div style="color:var(--text-3);">Dilewati karena sudah berisi: {hasilSalin.sub_dilewati.join(", ")}</div>
      {/if}
      <div style="color:var(--text-3); margin-top:6px;">Kondisi setelah salin tercatat di Riwayat Rekam.</div>
    </div>
    <div style="display:flex; justify-content:flex-end; margin-top:16px;">
      <button onclick={() => showSalin = false} class="btn btn-primary">Tutup</button>
    </div>
  {:else if grupSumber.length === 0 && memuatSalin}
    <p style="font-size:13px; color:var(--text-3);">Memuat sumber...</p>
  {:else}
    <label for="sumber-salin" class="label" style="display:block; margin-bottom:4px;">Ambil dari</label>
    <select id="sumber-salin" class="input" style="width:100%; margin-bottom:14px;" bind:value={kunciSumber} onchange={muatPratinjau}>
      {#each grupSumber as g}
        <optgroup label="Tahun {g.tahun}">
          {#each g.pilihan as p}
            <option value={p.kunci} disabled={!p.bisa}>{p.label}</option>
          {/each}
        </optgroup>
      {/each}
    </select>

    {#if pratinjau}
      {#if pratinjau.sub_kegiatan.length === 0}
        <p style="font-size:13px; color:var(--text-3);">Sumber ini tidak berisi sub kegiatan.</p>
      {:else}
        <div class="label" style="margin-bottom:6px;">Sub kegiatan yang disalin</div>
        <div class="daftar-salin">
          {#each pratinjau.sub_kegiatan as s (s.master_sub_kegiatan_id)}
            <label class="baris-salin" class:redup={s.sudah_berisi}>
              <input type="checkbox" checked={dipilih.has(s.master_sub_kegiatan_id)} disabled={s.sudah_berisi}
                onchange={() => toggleSub(s.master_sub_kegiatan_id)} />
              <div style="flex:1; min-width:0;">
                <div style="font-size:12px; font-weight:600;">{s.kode} — {s.uraian}</div>
                <div style="font-size:12px; color:var(--text-3);">
                  {s.jumlah_item} item · pagu {formatRp(s.pagu)}
                  {#if s.sudah_berisi}· <b>sudah berisi di tahun ini, dilewati</b>{:else if s.sudah_ada}· sudah ada (kosong), rincian akan diisi{/if}
                </div>
              </div>
              <div style="font-size:12px; font-weight:600; white-space:nowrap;">{formatRp(s.total_rincian)}</div>
            </label>
          {/each}
        </div>

        <div style="display:flex; flex-direction:column; gap:6px; margin:14px 0; font-size:12px;">
          <label style="display:flex; gap:8px; align-items:center; cursor:pointer;">
            <input type="checkbox" bind:checked={salinPagu} /> Salin juga pagu sub kegiatan
          </label>
          <label style="display:flex; gap:8px; align-items:center; cursor:pointer;">
            <input type="checkbox" bind:checked={sesuaikanHarga} /> Sesuaikan harga dengan SHS tahun {tahunAktif?.tahun} bila barangnya cocok
          </label>
          <div style="font-size:12px; color:var(--text-3);">Realisasi tidak ikut disalin. Data tahun sumber tidak berubah.</div>
        </div>

        <div style="display:flex; justify-content:space-between; align-items:center; gap:12px;">
          <div style="font-size:12px; color:var(--text-2);">{ringkasanPilih.sub} sub kegiatan · {ringkasanPilih.item} item · {formatRp(ringkasanPilih.total)}</div>
          <div style="display:flex; gap:8px;">
            <button onclick={() => showSalin = false} class="btn btn-ghost">Batal</button>
            <button onclick={jalankanSalin} disabled={submitting || dipilih.size === 0} class="btn btn-primary">
              {submitting ? "Menyalin..." : "Salin"}
            </button>
          </div>
        </div>
      {/if}
    {:else if memuatSalin}
      <p style="font-size:13px; color:var(--text-3);">Memuat pratinjau...</p>
    {/if}
  {/if}
</Modal>

<style>
  .kecil { font-size: 12px; font-weight: 400; color: var(--text-2); }
  .program { margin-bottom: 16px; }
  .kolom {
    display: grid; grid-template-columns: minmax(0, 1fr) repeat(3, 128px) 28px; align-items: center; gap: 12px;
    padding: 0 16px; font-variant-numeric: tabular-nums;
  }
  .n { text-align: right; white-space: nowrap; font-size: 13px; }
  .n.ada { color: var(--warning); }
  .kode { font-weight: 400; color: var(--text-3); }
  /* <main> berjarak atas 24px */
  .judul { position: sticky; top: -24px; z-index: 5; margin-bottom: 6px; padding: 8px 17px; background: var(--bg); font-size: 12px; color: var(--text-2); }
  .judul span:not(:first-child) { text-align: right; }
  .kepala-program { padding-top: 10px; padding-bottom: 10px; border-radius: 8px 8px 0 0; background: var(--surface-2); font-weight: 600; color: var(--text-2); }
  .kepala-program h3, .kepala-kegiatan h4 { font-size: 12px; font-weight: 600; letter-spacing: 0; }
  .kepala-kegiatan { padding-top: 10px; padding-bottom: 4px; border-top: 1px solid var(--border); color: var(--text-2); }
  .kepala-kegiatan + .sub { border-top: none; }
  .sub { border-top: 1px solid var(--border); }
  .sub:hover { background: var(--surface-2); }
  .sub:last-child { border-radius: 0 0 8px 8px; }
  .sub.terakhir { box-shadow: inset 3px 0 0 var(--accent); }
  .sub > a { min-width: 0; padding: 9px 0; }
  .nama { display: block; font-weight: 600; }
  .perlu { color: var(--warning); }
  .lebih { color: var(--danger); }
  .ubah-pagu { display: flex; grid-column: 2 / 5; gap: 6px; }
  .saringan { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 12px; }
  .cip {
    padding: 5px 12px; border: 1px solid var(--border); border-radius: 999px; background: none;
    font: inherit; font-size: 12px; font-weight: 600; color: var(--text-2); cursor: pointer;
  }
  .cip span { font-weight: 400; }
  .cip:hover:not(:disabled) { background: var(--surface-2); color: var(--text); }
  .cip:disabled { opacity: .5; cursor: default; }
  .cip.aktif { border-color: var(--accent); background: var(--accent); color: var(--on-accent); }
  .daftar-salin {
    max-height: 300px; overflow-y: auto;
    border: 1px solid var(--border); border-radius: 8px;
  }
  .baris-salin {
    display: flex; gap: 10px; align-items: center; padding: 8px 12px; cursor: pointer;
    border-top: 1px solid var(--border);
  }
  .baris-salin:first-child { border-top: none; }
  .baris-salin.redup { opacity: .55; cursor: default; }
</style>
