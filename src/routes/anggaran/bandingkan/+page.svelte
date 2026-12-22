<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran { id: number; tahun_anggaran_id: number; tahap: string; }
  interface Penetapan {
    id: number;
    jenis: string;
    nomor: string | null;
    tanggal: string | null;
    created_at: string;
    rekam_id: number | null;
  }
  interface Rekam {
    id: number;
    jenis: "manual" | "otomatis" | "penetapan";
    pesan: string;
    created_at: string;
  }
  type Sumber =
    | { jenis: "sekarang"; anggaran_id: number }
    | { jenis: "rekam"; id: number }
    | { jenis: "penetapan"; id: number };

  interface Simpul {
    tingkat: "sub_kegiatan" | "rekening" | "pengelompokan" | "keterangan" | "item";
    label: string;
    a: number | null;
    b: number | null;
    selisih: number;
    status: "tambah" | "hapus" | "ubah" | "sama";
    perubahan: string[];
    anak: Simpul[];
    pagu_a?: number | null;
    pagu_b?: number | null;
  }
  interface Hasil {
    label_a: string;
    label_b: string;
    sampai_item: boolean;
    total_pagu_a: number;
    total_pagu_b: number;
    total_rincian_a: number;
    total_rincian_b: number;
    ringkasan_item: { tambah: number; hapus: number; ubah: number };
    sub_kegiatan: Simpul[];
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
  let terbuka = $state<Set<string>>(new Set());

  function waktuLokal(s: string) {
    const d = new Date(s.replace(" ", "T") + "Z");
    if (isNaN(d.getTime())) return s;
    return d.toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
  }

  onMount(async () => {
    try {
      const tahun = (await invoke<TahunAnggaran[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!tahun) return;
      anggaran = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahun.id });
      if (!anggaran) return;
      const [penetapan, rekam] = await Promise.all([
        invoke<Penetapan[]>("get_penetapan", { anggaranId: anggaran.id }),
        invoke<Rekam[]>("get_rekam", { anggaranId: anggaran.id }),
      ]);

      const daftar: Pilihan[] = [
        { kunci: "sekarang", label: "Kondisi sekarang", sumber: { jenis: "sekarang", anggaran_id: anggaran.id } },
      ];
      // Penetapan terbaru dulu
      for (const p of [...penetapan].reverse()) {
        const nama = `${p.jenis}${p.nomor ? " " + p.nomor : ""}`;
        const tgl = p.tanggal || waktuLokal(p.created_at);
        const lama = p.rekam_id === null ? " · hanya sub kegiatan" : "";
        daftar.push({ kunci: `p${p.id}`, label: `Penetapan ${nama} — ${tgl}${lama}`, sumber: { jenis: "penetapan", id: p.id } });
      }
      // Rekam penetapan sudah terwakili oleh entri penetapan di atas
      for (const r of rekam.filter(r => r.jenis !== "penetapan")) {
        daftar.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan} — ${waktuLokal(r.created_at)}`, sumber: { jenis: "rekam", id: r.id } });
      }
      pilihan = daftar;

      // Default: penetapan terakhir (atau rekam terakhir) vs kondisi sekarang
      kunciA = daftar[1]?.kunci ?? "";
      if (kunciA) await muatHasil();
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  });

  async function muatHasil() {
    const a = pilihan.find(p => p.kunci === kunciA);
    const b = pilihan.find(p => p.kunci === kunciB);
    if (!a || !b) return;
    if (a.kunci === b.kunci) { hasil = null; return; }
    memuatHasil = true;
    try {
      hasil = await invoke<Hasil>("bandingkan", { a: a.sumber, b: b.sumber });
      // Buka otomatis sub kegiatan & rekening yang berubah
      const buka = new Set<string>();
      hasil.sub_kegiatan.forEach((s, i) => {
        if (s.status === "sama") return;
        buka.add(`${i}`);
        s.anak.forEach((r, j) => { if (r.status !== "sama") buka.add(`${i}.${j}`); });
      });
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
  function warnaSelisih(n: number) {
    if (Math.abs(n) < 0.5) return "var(--text-3)";
    return n > 0 ? "#15803d" : "#b91c1c";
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
  let jumlahSubBerubah = $derived(hasil ? hasil.sub_kegiatan.filter(n => n.status !== "sama").length : 0);
</script>

{#snippet baris(n: Simpul, path: string)}
  {@const bisaBuka = n.anak.length > 0}
  {@const buka = terbuka.has(path)}
  {@const st = statusConfig[n.status]}
  {@const tebal = n.tingkat === "sub_kegiatan" || n.tingkat === "rekening"}
  <div class="baris" class:baris-sub={n.tingkat === "sub_kegiatan"} class:coret={n.status === "hapus"}>
    <div class="sel-label" style="padding-left:{indentasi[n.tingkat] * 18 + 8}px;">
      {#if bisaBuka}
        <button class="panah" onclick={() => toggle(path)} aria-label={buka ? "Tutup" : "Buka"}>{buka ? "▾" : "▸"}</button>
      {:else}
        <span class="panah-kosong"></span>
      {/if}
      <div style="min-width:0;">
        <div class="uraian" style="font-weight:{tebal ? 600 : 400};">{n.label}</div>
        {#each n.perubahan as p}
          <div class="perubahan">{p}</div>
        {/each}
      </div>
    </div>
    <div class="sel-angka">{formatRp(n.a)}</div>
    <div class="sel-angka">{formatRp(n.b)}</div>
    <div class="sel-angka" style="color:{warnaSelisih(n.selisih)}; font-weight:600;">{formatSelisih(n.selisih)}</div>
    <div class="sel-status">
      {#if n.status !== "sama"}
        <span class="lencana" style="background:{st.warna};">{st.label}</span>
      {/if}
    </div>
  </div>
  {#if buka}
    {#each n.anak as anak, i}
      {#if !hanyaBerubah || anak.status !== "sama"}
        {@render baris(anak, `${path}.${i}`)}
      {/if}
    {/each}
  {/if}
{/snippet}

<div class="page-header">
  <div><a href="/anggaran" style="font-size:12px; color:var(--text-3); text-decoration:none;">← Anggaran</a></div>
  <h2>Bandingkan</h2>
  <p>Kondisi sekarang, rekam, atau penetapan — sampai level item</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !anggaran}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else if pilihan.length < 2}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3); margin-bottom:12px;">Belum ada rekam atau penetapan untuk dibandingkan dengan kondisi sekarang.</p>
    <a href="/anggaran" class="btn btn-primary">Buat Rekam di halaman Anggaran →</a>
  </div>
{:else}
  <!-- Pemilih A / B -->
  <div class="card" style="padding:16px; margin-bottom:16px; display:flex; gap:12px; align-items:flex-end; flex-wrap:wrap;">
    <div style="flex:1; min-width:260px;">
      <label for="pilih-a" class="label" style="display:block; margin-bottom:4px;">Dari (A)</label>
      <select id="pilih-a" class="input" bind:value={kunciA} onchange={muatHasil}>
        {#each pilihan as p}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </div>
    <button onclick={tukar} class="btn btn-ghost" title="Tukar A dan B" style="margin-bottom:1px;">⇄</button>
    <div style="flex:1; min-width:260px;">
      <label for="pilih-b" class="label" style="display:block; margin-bottom:4px;">Ke (B)</label>
      <select id="pilih-b" class="input" bind:value={kunciB} onchange={muatHasil}>
        {#each pilihan as p}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </div>
  </div>

  {#if kunciA === kunciB}
    <p style="font-size:13px; color:var(--text-3);">Pilih dua kondisi yang berbeda.</p>
  {:else if memuatHasil && !hasil}
    <p style="font-size:13px; color:var(--text-3);">Membandingkan...</p>
  {:else if hasil}
    <!-- Ringkasan -->
    <div style="display:grid; grid-template-columns:repeat(3,1fr); gap:12px; margin-bottom:16px;">
      <div class="card" style="padding:14px 16px;">
        <div class="ringkas-judul">Total pagu</div>
        <div class="ringkas-nilai">{formatRp(hasil.total_pagu_b)}</div>
        <div style="font-size:12px; color:{warnaSelisih(hasil.total_pagu_b - hasil.total_pagu_a)};">{formatSelisih(hasil.total_pagu_b - hasil.total_pagu_a)} dari {formatRp(hasil.total_pagu_a)}</div>
      </div>
      <div class="card" style="padding:14px 16px;">
        <div class="ringkas-judul">Total rincian</div>
        <div class="ringkas-nilai">{formatRp(hasil.total_rincian_b)}</div>
        <div style="font-size:12px; color:{warnaSelisih(hasil.total_rincian_b - hasil.total_rincian_a)};">{formatSelisih(hasil.total_rincian_b - hasil.total_rincian_a)} dari {formatRp(hasil.total_rincian_a)}</div>
      </div>
      <div class="card" style="padding:14px 16px;">
        <div class="ringkas-judul">Perubahan</div>
        {#if hasil.sampai_item}
          <div class="ringkas-nilai" style="font-size:15px;">
            <span style="color:#15803d;">+{hasil.ringkasan_item.tambah}</span> ·
            <span style="color:#b91c1c;">−{hasil.ringkasan_item.hapus}</span> ·
            <span style="color:#b45309;">~{hasil.ringkasan_item.ubah}</span> item
          </div>
          <div style="font-size:12px; color:var(--text-3);">baru · dihapus · berubah, di {jumlahSubBerubah} sub kegiatan</div>
        {:else}
          <div class="ringkas-nilai" style="font-size:15px;">{jumlahSubBerubah} sub kegiatan</div>
          <div style="font-size:12px; color:var(--text-3);">berubah</div>
        {/if}
      </div>
    </div>

    {#if !hasil.sampai_item}
      <div class="card" style="padding:10px 14px; margin-bottom:12px; border-color:#b45309; font-size:12px; color:var(--text-2);">
        Salah satu sisi adalah penetapan format lama yang hanya menyimpan total per sub kegiatan, jadi perbandingan berhenti di tingkat sub kegiatan.
      </div>
    {/if}

    <!-- Kontrol -->
    <div style="display:flex; align-items:center; gap:12px; margin-bottom:8px; flex-wrap:wrap;">
      <label style="font-size:12px; display:flex; align-items:center; gap:6px; cursor:pointer;">
        <input type="checkbox" bind:checked={hanyaBerubah} /> Hanya yang berubah
      </label>
      {#if hasil.sampai_item}
        <button onclick={() => bukaSemua(true)} class="btn btn-ghost" style="font-size:11px;">Buka semua</button>
        <button onclick={() => bukaSemua(false)} class="btn btn-ghost" style="font-size:11px;">Tutup semua</button>
      {/if}
      {#if memuatHasil}<span style="font-size:11px; color:var(--text-3);">Memperbarui...</span>{/if}
    </div>

    <!-- Tabel -->
    <div class="card tabel">
      <div class="baris kepala">
        <div class="sel-label" style="padding-left:8px;">Uraian</div>
        <div class="sel-angka" title={hasil.label_a}>A</div>
        <div class="sel-angka" title={hasil.label_b}>B</div>
        <div class="sel-angka">Selisih</div>
        <div class="sel-status"></div>
      </div>
      {#if subTampil.length === 0}
        <div style="padding:24px; text-align:center; font-size:13px; color:var(--text-3);">Tidak ada perbedaan.</div>
      {:else}
        {#each subTampil as { n, i } (i)}
          {@render baris(n, `${i}`)}
        {/each}
      {/if}
    </div>
    <div style="font-size:11px; color:var(--text-3); margin-top:8px;">A = {hasil.label_a} · B = {hasil.label_b}</div>
  {/if}
{/if}

<style>
  .tabel { padding: 0; overflow: hidden; }
  .baris {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 150px 150px 150px 80px;
    align-items: start;
    border-top: 1px solid var(--border);
    font-size: 12px;
  }
  .baris.kepala {
    border-top: none;
    background: var(--surface-2);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-3);
  }
  .baris-sub { background: var(--surface-2); }
  .kepala .sel-label, .kepala .sel-angka { padding-top: 8px; padding-bottom: 8px; }
  .sel-label { display: flex; gap: 6px; padding: 7px 8px; min-width: 0; }
  .sel-angka { text-align: right; padding: 7px 10px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .sel-status { padding: 7px 8px; text-align: right; }
  .uraian { color: var(--text); overflow-wrap: anywhere; }
  .coret .uraian { text-decoration: line-through; color: var(--text-3); }
  .perubahan { font-size: 11px; color: #b45309; margin-top: 2px; }
  .panah {
    background: none; border: none; cursor: pointer; padding: 0; width: 14px;
    color: var(--text-3); font-size: 11px; font-family: inherit; line-height: 18px;
  }
  .panah-kosong { display: inline-block; width: 14px; flex-shrink: 0; }
  .lencana { font-size: 10px; font-weight: 700; padding: 2px 6px; border-radius: 3px; color: #fff; white-space: nowrap; }
  .ringkas-judul { font-size: 11px; color: var(--text-3); margin-bottom: 4px; }
  .ringkas-nilai { font-size: 17px; font-weight: 700; margin-bottom: 2px; }
</style>
