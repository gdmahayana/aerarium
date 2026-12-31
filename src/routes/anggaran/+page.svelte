<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";
  import { segarkanUjiCobaAktif, type Rekam, type RuangKerja } from "$lib/stores/ruang-kerja";
  import { adalahPergeseran, type JenisTag, type Penetapan, type SuratEdaran } from "$lib/tag";
  import BeriTag from "$lib/components/BeriTag.svelte";
  import EksporDisplan from "$lib/components/EksporDisplan.svelte";
  import CatatPergeseran from "$lib/components/CatatPergeseran.svelte";
  import LangkahBerikutnya from "$lib/components/LangkahBerikutnya.svelte";
  import PosisiAnggaran from "$lib/components/PosisiAnggaran.svelte";
  import RiwayatAnggaran from "$lib/components/RiwayatAnggaran.svelte";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let anggaran = $state<{ id: number; tahap: string } | null>(null);
  let ruang = $state<RuangKerja | null>(null);
  let suratEdaran = $state<SuratEdaran[]>([]);
  let penetapan = $state<Penetapan[]>([]);
  let loading = $state(true);
  let formTag = $state<{ jenis?: JenisTag; rekam?: Rekam; ubah?: Penetapan } | null>(null);

  let keDisplan = $state(false);
  let adaDpa = $derived(penetapan.some(p => p.jenis !== "RKA" && p.jenis !== "APBD"));

  /** Isi yang sedang dikerjakan: uji coba yang aktif atau anggaran utama */
  let isi = $derived(ruang?.uji_coba.find(u => u.id === ruang!.uji_coba_aktif_id)?.ringkasan ?? ruang?.utama);
  let sisa = $derived(isi ? isi.total_pagu - isi.total_rincian : 0);

  onMount(async () => {
    try {
      tahunAktif = (await invoke<TahunAnggaran[]>("get_tahun_anggaran")).find(t => t.aktif) ?? null;
      if (tahunAktif) await muat();
    } catch (e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    const a = await invoke<{ id: number; tahap: string }>("get_anggaran", { tahunAnggaranId: tahunAktif!.id });
    [ruang, suratEdaran, penetapan] = await Promise.all([
      invoke<RuangKerja>("get_ruang_kerja", { anggaranId: a.id }),
      invoke<SuratEdaran[]>("get_surat_edaran", { anggaranId: a.id }),
      invoke<Penetapan[]>("get_penetapan", { anggaranId: a.id }),
    ]);
    anggaran = a;
    await segarkanUjiCobaAktif();
  }

  function selesaiTag() {
    formTag = null;
    muat().catch(e => toast.error(String(e)));
  }
</script>

<div class="page-header">
  <h2>Anggaran {tahunAktif?.tahun ?? ""}</h2>
  {#if adaDpa}<button class="btn btn-ghost" onclick={() => keDisplan = true}>Ekspor untuk Displan</button>{/if}
</div>

{#if loading}
  <p class="info">Memuat...</p>
{:else if !tahunAktif}
  <div class="card" style="padding:48px; text-align:center; max-width:400px; margin:60px auto;">
    <p style="font-size:14px; font-weight:600; margin-bottom:8px;">Selamat datang di Aerarium</p>
    <p class="info" style="margin-bottom:16px;">Mulai dengan memilih tahun anggaran yang akan disusun.</p>
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else if anggaran && ruang && isi}
  <PosisiAnggaran
    anggaranId={anggaran.id} tahap={anggaran.tahap} {penetapan} {suratEdaran}
    onberitag={(jenis) => formTag = { jenis }} onperbaiki={(ubah) => formTag = { ubah }} onberubah={muat}
  />

  <LangkahBerikutnya anggaranId={anggaran.id} {ruang} {penetapan} />

  <div class="angka">
    <div class="card">
      <span>Pagu</span>
      <strong>{formatRp(isi.total_pagu)}</strong>
      <span>{isi.jumlah_sub_kegiatan} sub kegiatan</span>
    </div>
    <div class="card">
      <span>Rincian belanja</span>
      <strong>{formatRp(isi.total_rincian)}</strong>
      <span>{isi.jumlah_item} item</span>
    </div>
    <div class="card">
      <span>{sisa <= -1 ? "Melebihi pagu" : "Sisa pagu"}</span>
      <strong class:lebih={sisa <= -1}>{formatRp(Math.abs(sisa) < 1 ? 0 : Math.abs(sisa))}</strong>
      <span>{sisa <= -1 ? "rincian perlu dikurangi" : !isi.total_pagu ? "pagu belum diisi" : sisa < 1 ? "semua pagu sudah dirinci" : "belum dirinci"}</span>
    </div>
  </div>

  <RiwayatAnggaran {ruang} {penetapan} onberitag={(rekam) => formTag = { rekam }} />

  {#if keDisplan}<EksporDisplan anggaranId={anggaran.id} {penetapan} onclose={() => keDisplan = false} />{/if}
  {#if formTag?.ubah && adalahPergeseran(formTag.ubah)}
    <CatatPergeseran anggaranId={anggaran.id} ubah={formTag.ubah} onclose={() => formTag = null} onselesai={selesaiTag} />
  {:else if formTag}
    <BeriTag
      anggaranId={anggaran.id} {penetapan} {suratEdaran} awal={formTag.jenis} rekam={formTag.rekam} ubah={formTag.ubah}
      onclose={() => formTag = null} onselesai={selesaiTag}
    />
  {/if}
{/if}

<style>
  .page-header { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .info { font-size: 13px; color: var(--text-2); }
  .angka { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-bottom: 16px; }
  .angka .card { display: flex; flex-direction: column; padding: 14px 16px; font-size: 12px; color: var(--text-2); }
  .angka strong { font-size: 18px; color: var(--text); font-variant-numeric: tabular-nums; }
  .angka .lebih { color: var(--danger); }
</style>
