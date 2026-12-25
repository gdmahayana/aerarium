<script lang="ts">
  import { onMount } from "svelte";
  import { afterNavigate } from "$app/navigation";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import { cadanganOtomatis, cadanganTerakhir, jalankanCadanganOtomatis, segarkanCadangan, umurCadangan } from "$lib/stores/cadangan";
  import Modal from "$lib/components/Modal.svelte";

  interface IsiData {
    tahun: { tahun: number; jumlah_sub_kegiatan: number; jumlah_item: number; total_pagu: number }[];
    jumlah_rekam: number;
    jumlah_shs: number;
  }
  interface Salinan { path: string; sebab: "pembaruan" | "pemulihan"; waktu: string; ukuran: number }
  interface Info { isi: IsiData; salinan: Salinan[] }

  let info = $state<Info | null>(null);
  let galat = $state("");
  let sibuk = $state<"cadangkan" | "otomatis" | "periksa" | "pulihkan" | null>(null);
  /** Cadangan yang sudah diperiksa dan menunggu persetujuan untuk dipulihkan */
  let calon = $state<{ path: string; isi: IsiData } | null>(null);
  let kembali = $state("/anggaran");

  // Halaman ini bisa dibuka dari mana saja lewat bilah samping
  afterNavigate(({ from }) => {
    if (from?.url && from.url.pathname !== "/cadangan") kembali = from.url.pathname + from.url.search;
  });

  onMount(muat);

  async function muat() {
    try {
      info = await invoke<Info>("get_info_cadangan");
    } catch (e) { galat = String(e); }
  }

  const angka = (n: number) => n.toLocaleString("id-ID");
  const ukuran = (b: number) => `${(b / 1_048_576).toLocaleString("id-ID", { maximumFractionDigits: 1 })} MB`;
  const namaFile = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const folder = (p: string) => p.slice(0, p.length - namaFile(p).length);

  async function cadangkan() {
    sibuk = "cadangkan";
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const kini = new Date();
      const dua = (n: number) => String(n).padStart(2, "0");
      const nama = `cadangan-aerarium-${kini.getFullYear()}-${dua(kini.getMonth() + 1)}-${dua(kini.getDate())}-${dua(kini.getHours())}${dua(kini.getMinutes())}.db`;
      const outputPath = await save({
        title: "Simpan cadangan",
        filters: [{ name: "Cadangan Aerarium", extensions: ["db"] }],
        defaultPath: ($cadanganTerakhir ? folder($cadanganTerakhir.path) : "") + nama,
      });
      if (!outputPath) return;
      await invoke("cadangkan_data", { outputPath });
      await segarkanCadangan();
      toast.success(`Cadangan tersimpan: ${namaFile(outputPath)}`, 6000);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = null; }
  }

  async function pilihFolder() {
    sibuk = "otomatis";
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const folder = await open({ title: "Pilih folder cadangan otomatis", directory: true, defaultPath: $cadanganOtomatis?.folder });
      if (!folder) return;
      await invoke("atur_cadangan_otomatis", { folder });
      await cobaOtomatis();
      if (!$cadanganOtomatis?.gagal) toast.success("Cadangan otomatis menyala", 5000);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = null; }
  }

  async function cobaOtomatis() {
    sibuk = "otomatis";
    try {
      await jalankanCadanganOtomatis();
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = null; }
  }

  async function matikan() {
    sibuk = "otomatis";
    try {
      await invoke("atur_cadangan_otomatis", { folder: null });
      await jalankanCadanganOtomatis();
      toast.success("Cadangan otomatis dimatikan. File yang sudah ada tetap tersimpan.", 5000);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = null; }
  }

  async function pilihFile() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({
        title: "Pilih cadangan",
        filters: [{ name: "Cadangan Aerarium", extensions: ["db"] }, { name: "Semua file", extensions: ["*"] }],
        defaultPath: $cadanganTerakhir ? folder($cadanganTerakhir.path) : undefined,
      });
      if (path) await periksa(path as string);
    } catch (e) { toast.error(String(e)); }
  }

  async function periksa(path: string) {
    sibuk = "periksa";
    try {
      calon = { path, isi: await invoke<IsiData>("periksa_cadangan", { filePath: path }) };
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = null; }
  }

  async function pulihkan() {
    if (!calon) return;
    sibuk = "pulihkan";
    try {
      await invoke("pulihkan_data", { filePath: calon.path });
      // Semua halaman memegang data lama, jadi aplikasi dimuat ulang penuh
      window.location.assign("/cadangan?pulih=1");
    } catch (e) {
      toast.error(String(e));
      sibuk = null;
    }
  }

  onMount(() => {
    if (new URLSearchParams(window.location.search).has("pulih")) {
      history.replaceState(history.state, "", "/cadangan");
      toast.success("Data dipulihkan. Isi sebelumnya ada di daftar salinan otomatis.", 8000);
    }
  });
</script>

{#snippet isiData(isi: IsiData)}
  {#if isi.tahun.length === 0}
    <p class="redup">Belum ada tahun anggaran.</p>
  {:else}
    <table>
      <thead><tr><th>Tahun</th><th class="kanan">Sub kegiatan</th><th class="kanan">Item</th><th class="kanan">Total pagu</th></tr></thead>
      <tbody>
        {#each isi.tahun as t}
          <tr><td><strong>{t.tahun}</strong></td><td class="kanan">{angka(t.jumlah_sub_kegiatan)}</td><td class="kanan">{angka(t.jumlah_item)}</td><td class="kanan">{formatRp(t.total_pagu)}</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="redup" style="margin-top:8px;">{angka(isi.jumlah_rekam)} rekam · {angka(isi.jumlah_shs)} SHS</p>
{/snippet}

<div><a href={kembali} style="font-size:12px; color:var(--text-2);">← Kembali</a></div>
<div class="page-header">
  <h2>Cadangan Data</h2>
  <p>Satu file cadangan memuat semuanya: seluruh tahun, rincian, rekam, uji coba, tag, dan SHS.</p>
</div>

{#if galat}
  <div class="card" style="padding:16px 20px; border-color:var(--danger); font-size:13px;">Data tidak bisa dibaca: {galat}</div>
{:else if !info}
  <p class="redup">Memuat...</p>
{:else}
  {@const umur = umurCadangan($cadanganTerakhir ?? null)}
  <div class="tumpuk">
    <section class="card">
      <h3>Cadangkan</h3>
      <p>
        {#if $cadanganTerakhir}
          Cadangan terakhir <strong style={umur.perlu ? "color:var(--warning);" : ""}>{umur.teks}</strong>, {formatWaktu($cadanganTerakhir.waktu)}.
          <span class="redup jalur">{$cadanganTerakhir.path}</span>
        {:else}
          <strong style="color:var(--warning);">Belum pernah dicadangkan.</strong>
        {/if}
      </p>
      <p class="redup">Simpan di luar laptop ini, misalnya flashdisk atau folder Google Drive, supaya tetap ada kalau laptopnya rusak.</p>
      <button class="btn btn-primary" onclick={cadangkan} disabled={sibuk !== null}>{sibuk === "cadangkan" ? "Mencadangkan..." : "Cadangkan sekarang"}</button>
    </section>

    {#if $cadanganOtomatis !== undefined}<section class="card">
      <h3>Otomatis tiap hari</h3>
      {#if $cadanganOtomatis}
        <p>Menyala. Satu file per hari disimpan ke:<span class="redup jalur">{$cadanganOtomatis.folder}</span></p>
        {#if $cadanganOtomatis.gagal}
          <p style="color:var(--warning);">{$cadanganOtomatis.gagal}</p>
        {/if}
        <p class="redup">Dibuat saat Aerarium dibuka, lalu diperbarui tiap jam kalau ada perubahan. Yang disimpan 30 hari terakhir.</p>
        <div style="display:flex; gap:8px;">
          {#if $cadanganOtomatis.gagal}
            <button class="btn btn-secondary" onclick={cobaOtomatis} disabled={sibuk !== null}>{sibuk === "otomatis" ? "Mencadangkan..." : "Coba lagi"}</button>
          {/if}
          <button class="btn btn-ghost" onclick={pilihFolder} disabled={sibuk !== null}>Ganti folder...</button>
          <button class="btn btn-ghost" onclick={matikan} disabled={sibuk !== null}>Matikan</button>
        </div>
      {:else}
        <p>Pilih foldernya sekali, lalu Aerarium mencadangkan sendiri tiap hari saat dibuka.</p>
        <button class="btn btn-secondary" onclick={pilihFolder} disabled={sibuk !== null}>{sibuk === "otomatis" ? "Mencadangkan..." : "Pilih folder..."}</button>
      {/if}
    </section>{/if}

    <section class="card">
      <h3>Pulihkan</h3>
      <p>Mengganti seluruh isi Aerarium dengan isi file cadangan. Isinya ditampilkan dulu sebelum ada yang berubah.</p>
      <button class="btn btn-secondary" onclick={pilihFile} disabled={sibuk !== null}>{sibuk === "periksa" ? "Memeriksa..." : "Pilih file cadangan..."}</button>
    </section>

    {#if info.salinan.length > 0}
      <section class="card">
        <h3>Salinan otomatis di laptop ini</h3>
        <p class="redup">Dibuat Aerarium sebelum pembaruan atau pemulihan. Ikut hilang kalau laptopnya rusak, jadi bukan pengganti cadangan.</p>
        {#each info.salinan as s (s.path)}
          <div class="baris">
            <div>
              <div>{s.sebab === "pemulihan" ? "Sebelum data dipulihkan" : "Sebelum pembaruan Aerarium"}</div>
              <div class="redup">{formatWaktu(s.waktu)} · {ukuran(s.ukuran)}</div>
            </div>
            <button class="btn btn-ghost" onclick={() => periksa(s.path)} disabled={sibuk !== null}>Pulihkan...</button>
          </div>
        {/each}
      </section>
    {/if}
  </div>

  <Modal open={calon !== null} judul="Pulihkan data ini?" lebar={560} onclose={() => { if (sibuk !== "pulihkan") calon = null; }}>
    {#if calon}
      <div class="redup jalur" style="margin-bottom:14px;">{calon.path}</div>
      <h4>Isi cadangan</h4>
      {@render isiData(calon.isi)}
      <h4 style="margin-top:16px;">Isi sekarang, akan diganti</h4>
      {@render isiData(info.isi)}
      <p style="margin:16px 0; font-size:13px;">Isi sekarang disalin dulu ke daftar salinan otomatis, jadi pemulihan ini masih bisa dibatalkan.</p>
      <div style="display:flex; gap:10px; justify-content:flex-end;">
        <button class="btn btn-ghost" onclick={() => calon = null} disabled={sibuk !== null}>Batal</button>
        <button class="btn btn-primary" onclick={pulihkan} disabled={sibuk !== null}>{sibuk === "pulihkan" ? "Memulihkan..." : "Pulihkan"}</button>
      </div>
    {/if}
  </Modal>
{/if}

<style>
  .tumpuk { display: flex; flex-direction: column; gap: 16px; max-width: 720px; }
  section { padding: 20px; font-size: 13px; }
  section h3 { font-size: 14px; margin-bottom: 8px; }
  section > p { margin-bottom: 12px; }
  h4 { font-size: 13px; margin-bottom: 6px; }
  .redup { font-size: 12px; color: var(--text-3); }
  .jalur { display: block; overflow-wrap: anywhere; }
  .baris { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid var(--border); }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th { text-align: left; font-size: 11px; color: var(--text-3); font-weight: 600; }
  th, td { padding: 4px 0; }
  .kanan { text-align: right; font-variant-numeric: tabular-nums; }
</style>
