<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { toast } from "$lib/stores/toast";
  import { formatWaktu } from "$lib/format";
  import type { Rekam, RuangKerja } from "$lib/stores/ruang-kerja";
  import type { Penetapan } from "$lib/tag";
  import { barisInduk, type Jenjang } from "$lib/rekening";
  import type { KodeShs as Kode } from "$lib/shs";
  import type { Kecil } from "$lib/anggap";
  import AnggapSama from "$lib/components/AnggapSama.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import KodeShs from "$lib/components/KodeShs.svelte";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran { id: number; tahun_anggaran_id: number; tahap: string; }
  type Sumber =
    | { jenis: "sekarang"; anggaran_id: number }
    | { jenis: "utama"; anggaran_id: number }
    | { jenis: "uji_coba"; id: number }
    | { jenis: "rekam"; id: number }
    | { jenis: "penetapan"; id: number };

  interface Ringkasan { tambah: number; hapus: number; ubah: number; }
  interface Simpul {
    tingkat: "sub_kegiatan" | "rekening" | "pengelompokan" | "keterangan" | "item";
    label: string;
    a: number | null;
    b: number | null;
    selisih: number;
    status: "tambah" | "hapus" | "ubah" | "sama";
    perubahan: string[];
    /** Perubahan yang boleh dianggap sama */
    kecil: Kecil[];
    anak: Simpul[];
    /** Hanya di tingkat selain item */
    ringkasan?: Ringkasan;
    /** Hanya di tingkat rekening: akun sampai rincian objek */
    induk?: Jenjang[];
    /** Hanya di tingkat item */
    shs?: Kode | null;
    tanpa_shs?: boolean;
    pagu_a?: number | null;
    pagu_b?: number | null;
  }
  interface Rekap {
    kode: string;
    level: number;
    tingkat: string;
    uraian: string | null;
    a: number;
    b: number;
    selisih: number;
    berubah: boolean;
  }
  interface Hasil {
    label_a: string;
    label_b: string;
    sampai_item: boolean;
    total_pagu_a: number;
    total_pagu_b: number;
    total_rincian_a: number;
    total_rincian_b: number;
    ringkasan_item: Ringkasan;
    dianggap: (Kecil & { sub: string; label: string })[];
    sub_kegiatan: Simpul[];
    rekap_rekening: Rekap[];
  }
  interface Pilihan { kunci: string; label: string; sumber: Sumber; }

  let loading = $state(true);
  let memuatHasil = $state(false);
  let anggaran = $state<Anggaran | null>(null);
  let pilihan = $state<Pilihan[]>([]);
  let kunciA = $state("");
  let kunciB = $state("sekarang");
  let hasil = $state<Hasil | null>(null);
  let hanyaBerubah = $state(true);
  let tampilan = $state<"sub" | "rekening">("sub");
  let mengekspor = $state(false);
  let terbuka = $state<Set<string>>(new Set());

  onMount(async () => {
    try {
      const tahun = (await invoke<TahunAnggaran[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!tahun) return;
      anggaran = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahun.id });
      if (!anggaran) return;
      const [penetapan, ruang] = await Promise.all([
        invoke<Penetapan[]>("get_penetapan", { anggaranId: anggaran.id }),
        invoke<RuangKerja>("get_ruang_kerja", { anggaranId: anggaran.id }),
      ]);
      const rekam: Rekam[] = ruang.rekam;

      const aktif = ruang.uji_coba.find(u => u.id === ruang.uji_coba_aktif_id);
      const daftar: Pilihan[] = [
        { kunci: "sekarang", label: aktif ? `Sekarang: uji coba ${aktif.nama}` : "Sekarang: anggaran utama", sumber: { jenis: "sekarang", anggaran_id: anggaran.id } },
      ];
      // Penetapan terbaru dulu
      for (const p of [...penetapan].reverse()) {
        const nama = `${p.nama}${p.nomor ? " " + p.nomor : ""}`;
        const tgl = p.tanggal || formatWaktu(p.created_at);
        const lama = !p.sampai_item ? " · hanya sub kegiatan" : "";
        daftar.push({ kunci: `p${p.id}`, label: `Tag ${nama} — ${tgl}${lama}`, sumber: { jenis: "penetapan", id: p.id } });
      }
      // Rekam bertag sudah terwakili oleh entri tag di atas
      for (const r of rekam.filter(r => !penetapan.some(p => p.rekam_id === r.id))) {
        daftar.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan ?? "(tanpa pesan)"} — ${formatWaktu(r.created_at)}`, sumber: { jenis: "rekam", id: r.id } });
      }
      // Default: penetapan terakhir (atau rekam terakhir) vs kondisi sekarang
      kunciA = daftar[1]?.kunci ?? "";
      // Cabang yang sedang dikerjakan sudah terwakili oleh "Kondisi sekarang"
      if (ruang.uji_coba_aktif_id !== null)
        daftar.push({ kunci: "utama", label: "Anggaran utama", sumber: { jenis: "utama", anggaran_id: anggaran.id } });
      for (const u of ruang.uji_coba.filter(u => u.id !== ruang.uji_coba_aktif_id))
        daftar.push({ kunci: `u${u.id}`, label: `Uji coba: ${u.nama}`, sumber: { jenis: "uji_coba", id: u.id } });
      pilihan = daftar;
      // ?a= dan ?b= memilih kedua sisinya, mis. ?a=utama dari halaman Anggaran
      const minta = (nama: string) => daftar.find(p => p.kunci === $page.url.searchParams.get(nama))?.kunci;
      kunciA = minta("a") ?? (kunciA || (daftar[1]?.kunci ?? ""));
      kunciB = minta("b") ?? kunciB;
      if (kunciA) await muatHasil();
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  });

  /** `tetap`: biarkan baris yang sedang terbuka, untuk perbandingan yang sama */
  async function muatHasil(tetap = false) {
    const a = pilihan.find(p => p.kunci === kunciA);
    const b = pilihan.find(p => p.kunci === kunciB);
    if (!a || !b) return;
    if (a.kunci === b.kunci) { hasil = null; return; }
    memuatHasil = true;
    try {
      hasil = await invoke<Hasil>("bandingkan", { a: a.sumber, b: b.sumber });
      if (tetap) return;
      // Bila perubahannya sedikit, langsung terbuka sampai itemnya. Bila banyak, cukup daftar sub kegiatannya
      const { tambah, hapus, ubah } = hasil.ringkasan_item;
      const buka = new Set<string>();
      const jalan = (n: Simpul, path: string) => {
        if (n.status === "sama" || !n.anak.length) return;
        buka.add(path);
        n.anak.forEach((a, i) => jalan(a, `${path}.${i}`));
      };
      if (tambah + hapus + ubah <= 40) hasil.sub_kegiatan.forEach((n, i) => jalan(n, `${i}`));
      terbuka = buka;
    } catch (e) {
      toast.error(String(e));
    } finally {
      memuatHasil = false;
    }
  }

  function tukar() {
    [kunciA, kunciB] = [kunciB, kunciA];
    muatHasil();
  }

  function toggle(path: string) {
    const s = new Set(terbuka);
    s.has(path) ? s.delete(path) : s.add(path);
    terbuka = s;
  }

  function bukaSemua(buka: boolean) {
    if (!buka || !hasil) { terbuka = new Set(); return; }
    const s = new Set<string>();
    const jalan = (n: Simpul, path: string) => {
      if (n.anak.length) s.add(path);
      n.anak.forEach((a, i) => jalan(a, `${path}.${i}`));
    };
    hasil.sub_kegiatan.forEach((n, i) => jalan(n, `${i}`));
    terbuka = s;
  }

  function formatRp(n: number | null | undefined) {
    if (n === null || n === undefined) return "—";
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0, maximumFractionDigits: 0 }).format(n);
  }
  function formatSelisih(n: number) {
    if (Math.abs(n) < 0.5) return "—";
    return (n > 0 ? "+" : "−") + formatRp(Math.abs(n));
  }
  function teksSelisih(a: number, b: number) {
    return Math.abs(b - a) < 0.5 ? "tidak berubah" : `${formatSelisih(b - a)} dari ${formatRp(a)}`;
  }
  // Naik atau turun belum tentu baik atau buruk, jadi cukup dibedakan dari nol
  function warnaSelisih(n: number) {
    return Math.abs(n) < 0.5 ? "var(--text-3)" : "var(--text)";
  }
  function teksRingkasan(r: Ringkasan | undefined) {
    if (!r) return "";
    return [[r.tambah, "baru"], [r.hapus, "dihapus"], [r.ubah, "berubah"]]
      .filter(([n]) => n)
      .map(([n, kata]) => `${n} item ${kata}`)
      .join(", ");
  }

  async function ekspor() {
    const a = pilihan.find(p => p.kunci === kunciA);
    const b = pilihan.find(p => p.kunci === kunciB);
    if (!a || !b) return;
    mengekspor = true;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const outputPath = await save({
        filters: [{ name: "Excel", extensions: ["xlsx"] }],
        defaultPath: "Perbandingan_Anggaran.xlsx",
      });
      if (!outputPath) return;
      await invoke("export_bandingkan", { a: a.sumber, b: b.sumber, hanyaBerubah, outputPath });
      toast.success("Perbandingan tersimpan ke Excel");
    } catch (e) {
      toast.error(String(e));
    } finally {
      mengekspor = false;
    }
  }

  async function eksporBahanRup() {
    const a = pilihan.find(p => p.kunci === kunciA);
    const b = pilihan.find(p => p.kunci === kunciB);
    if (!a || !b) return;
    mengekspor = true;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const outputPath = await save({
        filters: [{ name: "Excel", extensions: ["xlsx"] }],
        defaultPath: "Bahan_RUP.xlsx",
      });
      if (!outputPath) return;
      await invoke("ekspor_bahan_rup", { a: a.sumber, b: b.sumber, outputPath });
      toast.success("Bahan RUP tersimpan ke Excel");
    } catch (e) {
      toast.error(String(e));
    } finally {
      mengekspor = false;
    }
  }

  const statusConfig: Record<string, { label: string; warna: string }> = {
    tambah: { label: "baru", warna: "#15803d" },
    hapus: { label: "dihapus", warna: "#b91c1c" },
    ubah: { label: "berubah", warna: "#b45309" },
    sama: { label: "sama", warna: "#6b7280" },
  };

  const indentasi: Record<string, number> = { sub_kegiatan: 0, rekening: 1, pengelompokan: 2, keterangan: 3, item: 4 };

  let subTampil = $derived(
    hasil ? hasil.sub_kegiatan.map((n, i) => ({ n, i })).filter(({ n }) => !hanyaBerubah || n.status !== "sama") : []
  );
  /** Label sub kegiatan diawali kodenya */
  const kodeSub = (n: Simpul) => n.label.split(" ")[0];
  let rekapTampil = $derived(hasil ? hasil.rekap_rekening.filter(r => !hanyaBerubah || r.berubah) : []);
  const kumpulkan = (n: Simpul): Kecil[] => [...n.kecil, ...n.anak.flatMap(kumpulkan)];
  let semuaKecil = $derived(hasil ? hasil.sub_kegiatan.flatMap(kumpulkan) : []);
  let jumlahSubBerubah = $derived(hasil ? hasil.sub_kegiatan.filter(n => n.status !== "sama").length : 0);
</script>

{#snippet baris(n: Simpul, path: string)}
  {@const anak = n.anak}
  {@const adaKode = n.tingkat === "item" && (!!n.shs || !!n.tanpa_shs)}
  {@const bisaBuka = anak.length > 0 || adaKode}
  {@const buka = terbuka.has(path)}
  {@const st = statusConfig[n.status]}
  <div class="baris" class:baris-sub={n.tingkat === "sub_kegiatan"} class:coret={n.status === "hapus"}>
    <div class="sel-label" style="padding-left:{indentasi[n.tingkat] * 16 + 12}px;">
      {#if bisaBuka}
        <button class="panah" onclick={() => toggle(path)} aria-label={buka ? "Tutup" : "Buka"} aria-expanded={buka}>{buka ? "▾" : "▸"}</button>
      {:else}
        <span class="panah-kosong"></span>
      {/if}
      <div style="min-width:0;" title={n.induk?.length ? barisInduk(n.induk) : undefined}>
        <div class="uraian" class:kepala-grup={n.tingkat === "sub_kegiatan" || n.tingkat === "rekening"}>{n.label}</div>
        {#if !buka && n.status === "ubah" && teksRingkasan(n.ringkasan)}
          <div class="keterangan">{teksRingkasan(n.ringkasan)}</div>
        {/if}
        {#each n.perubahan as p}
          <div class="perubahan">{p}</div>
        {/each}
        {#if anggaran}<AnggapSama anggaranId={anggaran.id} kecil={n.kecil} semua={semuaKecil} onubah={() => muatHasil(true)} />{/if}
        {#if buka && n.shs}
          <KodeShs shs={n.shs} />
        {:else if buka && n.tanpa_shs}
          <div class="keterangan">Belum terhubung ke SHS, jadi kodenya belum ada</div>
        {/if}
      </div>
    </div>
    <div class="sel-angka">{formatRp(n.a ?? 0)}</div>
    <div class="sel-angka">{formatRp(n.b ?? 0)}</div>
    <div class="sel-angka selisih" style="color:{warnaSelisih(n.selisih)};">{formatSelisih(n.selisih)}</div>
    <div class="sel-status">
      <!-- Saat hanya yang berubah yang tampil, cukup yang baru dan yang dihapus yang ditandai -->
      {#if n.status !== "sama" && (n.status !== "ubah" || !hanyaBerubah)}
        <span class="lencana" style="background:{st.warna};">{st.label}</span>
      {/if}
    </div>
  </div>
  {#if buka}
    {#each anak as a, i}
      {#if !hanyaBerubah || a.status !== "sama"}
        {@render baris(a, `${path}.${i}`)}
      {/if}
    {/each}
  {/if}
{/snippet}

<div class="page-header">
  <h2>Bandingkan</h2>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !anggaran}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else if pilihan.length < 2}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3); margin-bottom:12px;">Belum ada rekam atau tag untuk dibandingkan dengan kondisi sekarang.</p>
    <a href="/anggaran" class="btn btn-primary">Buat rekam di halaman Anggaran</a>
  </div>
{:else}
  <!-- Pemilih A / B -->
  <div class="sisi-pilih">
    <label>Dari
      <select class="input" bind:value={kunciA} onchange={() => muatHasil()}>
        {#each pilihan as p}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </label>
    <button onclick={tukar} class="btn btn-ghost" title="Tukar kedua sisi" aria-label="Tukar kedua sisi">⇄</button>
    <label>Ke
      <select class="input" bind:value={kunciB} onchange={() => muatHasil()}>
        {#each pilihan as p}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </label>
  </div>

  {#if kunciA === kunciB}
    <p style="font-size:13px; color:var(--text-3);">Pilih dua kondisi yang berbeda.</p>
  {:else if memuatHasil && !hasil}
    <p style="font-size:13px; color:var(--text-3);">Membandingkan...</p>
  {:else if hasil}
    <!-- Ringkasan -->
    <p class="ringkas">
      {#if hasil.sampai_item}
        <strong>{teksRingkasan(hasil.ringkasan_item) || (jumlahSubBerubah ? "Hanya data di luar item yang berubah" : "Tidak ada item yang berubah")}</strong>{jumlahSubBerubah ? ` di ${jumlahSubBerubah} sub kegiatan` : ""}.
      {:else}
        <strong>{jumlahSubBerubah} sub kegiatan berubah.</strong>
      {/if}
      Rincian {formatRp(hasil.total_rincian_b)}, {teksSelisih(hasil.total_rincian_a, hasil.total_rincian_b)}. Pagu {formatRp(hasil.total_pagu_b)}, {teksSelisih(hasil.total_pagu_a, hasil.total_pagu_b)}.
    </p>

    {#if !hasil.sampai_item}
      <div class="card" style="padding:10px 14px; margin-bottom:12px; border-color:var(--warning); font-size:12px; color:var(--text-2);">
        Salah satu sisi adalah penetapan format lama yang hanya menyimpan total per sub kegiatan, jadi perbandingan berhenti di tingkat sub kegiatan.
      </div>
    {/if}

    <!-- Kontrol -->
    <div style="display:flex; align-items:center; gap:12px; margin-bottom:8px; flex-wrap:wrap;">
      <label style="font-size:12px; display:flex; align-items:center; gap:6px; cursor:pointer;">
        <input type="checkbox" bind:checked={hanyaBerubah} /> Hanya yang berubah
      </label>
      {#if hasil.sampai_item}
        <div class="pilih-tampilan">
          <button class:aktif={tampilan === "sub"} onclick={() => tampilan = "sub"}>Per sub kegiatan</button>
          <button class:aktif={tampilan === "rekening"} onclick={() => tampilan = "rekening"}>Per rekening</button>
        </div>
      {/if}
      {#if memuatHasil}<span style="font-size:12px; color:var(--text-2);">Memperbarui...</span>{/if}
      <span style="flex:1;"></span>
      {#if hasil.sampai_item}
        <button class="btn btn-ghost" style="font-size:12px;" disabled={mengekspor} onclick={eksporBahanRup}
          title="Daftar belanja di sisi Ke untuk mengisi RUP, beserta yang berubah sejak sisi Dari">Ekspor Bahan RUP</button>
      {/if}
      <MenuTombol label="Lainnya">
        {#if hasil.sampai_item && tampilan === "sub"}
          <button class="pilihan-menu" onclick={() => bukaSemua(true)}>Buka semua baris</button>
          <button class="pilihan-menu" onclick={() => bukaSemua(false)}>Tutup semua baris</button>
        {/if}
        <button class="pilihan-menu" disabled={mengekspor} onclick={ekspor}>Ekspor Excel</button>
      </MenuTombol>
      {#if hasil.sampai_item && jumlahSubBerubah}
        <a class="btn btn-primary" style="font-size:12px;" href="/anggaran/bandingkan/input?a={kunciA}&b={kunciB}"
          title="Sisi Dari dianggap isi SIPD sekarang, sisi Ke yang akan diketik">Buka lembar input SIPD</a>
      {/if}
    </div>

    {#if hasil.dianggap.length && anggaran}
      <details class="card dianggap">
        <summary>{hasil.dianggap.length} perbedaan kecil dianggap sama, jadi tidak ditampilkan</summary>
        {#each hasil.dianggap as d}
          <div class="satu">
            <div style="min-width:0;"><strong>{d.label}</strong> <span class="keterangan">{d.sub}</span><div class="keterangan">{d.teks}</div></div>
            <AnggapSama anggaranId={anggaran.id} kecil={[d]} batal onubah={() => muatHasil()} />
          </div>
        {/each}
      </details>
    {/if}

    <!-- Tabel -->
    <div class="card tabel">
      <div class="baris kepala">
        <div class="sel-label" style="padding-left:8px;">Uraian</div>
        <div class="sel-angka" title={hasil.label_a}>Dari</div>
        <div class="sel-angka" title={hasil.label_b}>Ke</div>
        <div class="sel-angka">Selisih</div>
        <div class="sel-status"></div>
      </div>
      {#if hasil.sampai_item && tampilan === "rekening"}
        {#each rekapTampil as r (r.kode)}
          <div class="baris" class:baris-sub={r.level <= 3}>
            <div class="sel-label" style="padding-left:{(r.level - 1) * 18 + 8}px;">
              <div style="min-width:0;">
                <div class="uraian" style="font-weight:{r.level <= 3 ? 600 : 400};">
                  {r.kode} — {r.uraian ?? "(nama belum ada di Master Data)"}
                </div>
                <div class="keterangan">{r.tingkat}</div>
              </div>
            </div>
            <div class="sel-angka">{formatRp(r.a)}</div>
            <div class="sel-angka">{formatRp(r.b)}</div>
            <div class="sel-angka" style="color:{warnaSelisih(r.selisih)}; font-weight:600;">{formatSelisih(r.selisih)}</div>
            <div class="sel-status"></div>
          </div>
        {:else}
          <div style="padding:24px; text-align:center; font-size:13px; color:var(--text-3);">Tidak ada rekening yang nilainya berubah.</div>
        {/each}
      {:else if subTampil.length === 0}
        <div style="padding:24px; text-align:center; font-size:13px; color:var(--text-3);">Tidak ada perbedaan.</div>
      {:else}
        {#each subTampil as { n, i }, u (i)}
          <KepalaKegiatan kode={kodeSub(n)} sebelum={subTampil[u - 1] ? kodeSub(subTampil[u - 1].n) : null} />
          {@render baris(n, `${i}`)}
        {/each}
      {/if}
    </div>
  {/if}
{/if}

<style>
  .dianggap { padding: 8px 14px; margin-bottom: 8px; font-size: 12px; color: var(--text-2); }
  .dianggap summary { cursor: pointer; }
  .satu { display: flex; justify-content: space-between; gap: 16px; padding: 8px 0; border-top: 1px solid var(--border); overflow-wrap: anywhere; }
  .satu:first-of-type { margin-top: 8px; }
  .tabel { padding: 0; overflow: hidden; }
  .baris:not(.kepala):hover { background: var(--surface-2); }
  .baris {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 136px 136px 136px 72px;
    align-items: start;
    border-top: 1px solid var(--border);
    font-size: 12px;
  }
  .baris.kepala {
    border-top: none;
    background: var(--surface-2);
    font-size:12px;
    font-weight: 600;
    color: var(--text-3);
  }
  .kepala-grup { font-weight: 600; }
  .selisih { font-weight: 600; }
  .baris-sub { background: var(--surface-2); }
  .kepala .sel-label, .kepala .sel-angka { padding-top: 8px; padding-bottom: 8px; }
  .sel-label { display: flex; gap: 6px; padding: 7px 8px; min-width: 0; }
  .sel-angka { text-align: right; padding: 7px 10px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .sel-status { padding: 7px 8px; text-align: right; }
  .uraian { color: var(--text); overflow-wrap: anywhere; }
  .coret .uraian { text-decoration: line-through; color: var(--text-3); }
  .keterangan { font-size:12px; color: var(--text-2); margin-top: 2px; }
  .pilih-tampilan { display: inline-flex; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
  .pilih-tampilan button {
    background: none; border: none; cursor: pointer; padding: 6px 12px;
    font: inherit; font-size:12px; font-weight: 600; color: var(--text-3);
  }
  .pilih-tampilan button.aktif { background: var(--accent); color: var(--on-accent); }
  .perubahan { font-size:12px; color: var(--warning); margin-top: 2px; }
  .panah {
    align-self: flex-start; background: none; border: none; cursor: pointer; padding: 0; width: 14px;
    color: var(--text-3); font-size:12px; font-family: inherit; line-height: 18px;
  }
  .panah-kosong { display: inline-block; width: 14px; flex-shrink: 0; }
  .lencana { font-size:11px; font-weight: 700; padding: 2px 6px; border-radius: 3px; color: #fff; white-space: nowrap; }
  .sisi-pilih { display: flex; align-items: flex-end; gap: 10px; margin-bottom: 14px; }
  .sisi-pilih label { flex: 1; min-width: 0; font-size: 12px; color: var(--text-2); }
  .ringkas { margin-bottom: 14px; font-size: 13px; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .ringkas strong { color: var(--text); }
</style>
