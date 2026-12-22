<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";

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
  interface MasterSubKegiatan {
    id: number;
    kode: string;
    uraian: string;
    aktif: boolean;
    master_kegiatan_id: number;
    kinerja: string | null;
    indikator: string | null;
    satuan: string | null;
  }

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let anggaran = $state<Anggaran | null>(null);
  let askList = $state<AnggaranSubKegiatan[]>([]);
  let mskAktif = $state<MasterSubKegiatan[]>([]);
  let loading = $state(true);
  let submitting = $state(false);
  let showForm = $state(false);
  let formMskId = $state<number | null>(null);
  let formPagu = $state("");
  let formTarget = $state("");
  let cariMsk = $state("");
  let editPaguId = $state<number | null>(null);
  let fPagu = $state<number | null>(null);

  onMount(async () => {
    try {
      const list = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = list.find(t => t.aktif) || null;
      if (tahunAktif) {
        anggaran = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahunAktif.id });
        if (anggaran) await muat();
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    if (!anggaran) return;
    [askList, mskAktif] = await Promise.all([
      invoke<AnggaranSubKegiatan[]>("get_anggaran_sub_kegiatan", { anggaranId: anggaran.id }),
      invoke<MasterSubKegiatan[]>("get_master_sub_kegiatan_aktif"),
    ]);
  }

  let mskBelumDitambah = $derived(
    mskAktif.filter(m => !askList.some(a => a.master_sub_kegiatan_id === m.id))
  );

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
      toast.success("Sub kegiatan berhasil ditambahkan");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function simpanPagu(ask: AnggaranSubKegiatan) {
    submitting = true;
    try {
      await invoke("update_anggaran_sub_kegiatan", {
        id: ask.id,
        pagu: fPagu || 0,
        sumberDanaId: ask.sumber_dana_id,
        lokasi: ask.lokasi,
        waktuPelaksanaan: ask.waktu_pelaksanaan,
        keluaran: ask.keluaran,
        targetKeluaran: ask.target_keluaran,
      });
      editPaguId = null;
      await muat();
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapus(id: number) {
    if (!(await confirm("Hapus sub kegiatan ini beserta semua rinciannya?"))) return;
    try {
      await invoke("hapus_anggaran_sub_kegiatan", { id });
      await muat();
    } catch(e) { toast.error(String(e)); }
  }


  function getMsk(id: number) {
    return mskAktif.find(m => m.id === id);
  }
</script>

<div class="page-header">
  <div><a href="/anggaran" style="font-size:12px; color:var(--text-3); text-decoration:none;">← Anggaran</a></div>
  <h2>Rincian Belanja</h2>
  <p>Daftar sub kegiatan dan rincian anggaran</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif || !anggaran}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:16px;">
    <div style="font-size:13px; color:var(--text-3);">{askList.length} sub kegiatan · total pagu {formatRp(askList.reduce((s,a) => s+a.pagu, 0))}</div>
    <button onclick={() => showForm = !showForm} class="btn btn-primary" style="font-size:12px;">+ Tambah Sub Kegiatan</button>
  </div>

  {#if showForm}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent);">
      <div style="font-size:12px; font-weight:600; margin-bottom:12px;">Tambah Sub Kegiatan</div>
      {#if mskBelumDitambah.length === 0}
        <p style="font-size:12px; color:var(--text-3);">Semua sub kegiatan aktif sudah ditambahkan. Tambah di <a href="/master-data">Master Data</a>.</p>
      {:else}
        <div style="display:flex; gap:10px; flex-wrap:wrap; align-items:flex-end;">
          <div style="flex:2; min-width:240px;">
            <div class="label" style="margin-bottom:4px;">Sub Kegiatan</div>
            <input class="input" style="margin-bottom:6px;" bind:value={cariMsk} placeholder="Cari kode atau nama..." />
            <select class="input" bind:value={formMskId}>
              <option value={null}>Pilih sub kegiatan...</option>
              {#each mskTersaring as m (m.id)}
                <option value={m.id}>{m.kode} — {m.uraian}</option>
              {/each}
            </select>
          </div>
          <div style="flex:0 0 160px;">
            <div class="label" style="margin-bottom:4px;">Pagu (Rp)</div>
            <input class="input" type="number" bind:value={formPagu} placeholder="0" />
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

  {#if askList.length === 0}
    <div class="card" style="padding:48px; text-align:center;">
      <p style="font-size:13px; color:var(--text-3); margin-bottom:12px;">Belum ada sub kegiatan. Tambah dari master data yang aktif.</p>
      <a href="/master-data" class="btn btn-ghost">Atur Master Data →</a>
    </div>
  {:else}
    <div style="display:flex; flex-direction:column; gap:8px;">
      {#each askList as ask}
        {@const msk = getMsk(ask.master_sub_kegiatan_id)}
        <div class="card" style="padding:14px 16px; display:flex; align-items:center; gap:12px;">
          <div style="flex:1;">
            <div style="font-size:12px; font-family:monospace; color:var(--text-3);">{msk?.kode || ask.master_sub_kegiatan_id}</div>
            <div style="font-size:13px; font-weight:600; color:var(--text);">{msk?.uraian || '—'}</div>
            {#if ask.keluaran || msk?.indikator}
              <div style="font-size:11px; color:var(--text-3); margin-top:2px;">{ask.keluaran || msk?.indikator}{#if ask.target_keluaran}: <strong>{ask.target_keluaran}</strong>{:else if msk?.satuan}{" "}({msk.satuan}){/if}</div>
            {/if}
          </div>
          <div style="text-align:right;">
            {#if editPaguId === ask.id}
              <form style="display:flex; gap:6px;" onsubmit={(e) => { e.preventDefault(); simpanPagu(ask); }}>
                <!-- svelte-ignore a11y_autofocus -->
                <input class="input" type="number" step="any" style="width:170px;" aria-label="Pagu" bind:value={fPagu} autofocus
                  onkeydown={(e) => { if (e.key === "Escape") editPaguId = null; }} />
                <button disabled={submitting} class="btn btn-primary" style="font-size:11px;">Simpan</button>
                <button type="button" onclick={() => editPaguId = null} class="btn btn-ghost" style="font-size:11px;">Batal</button>
              </form>
            {:else}
              <div style="font-size:14px; font-weight:700;">{formatRp(ask.pagu)}</div>
              <button onclick={() => { editPaguId = ask.id; fPagu = ask.pagu; }} style="background:none; border:none; padding:0; cursor:pointer; font:inherit; font-size:11px; color:var(--text-2); text-decoration:underline;">Ubah pagu</button>
            {/if}
          </div>
          <div style="display:flex; gap:6px;">
            <a href="/anggaran/sub/{ask.id}" class="btn btn-primary" style="font-size:11px;">Rincian →</a>
            <button onclick={() => hapus(ask.id)} class="btn btn-ghost" style="font-size:11px; color:var(--text-3);">Hapus</button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
{/if}
