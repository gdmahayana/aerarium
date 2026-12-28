<script lang="ts">
  import { tanya } from "$lib/stores/confirm";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { tulisAngka } from "$lib/angka";
  import { bacaRekening, indukRekening } from "$lib/rekening";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { bukaProfil, namaLengkap, profilOpd } from "$lib/stores/profil";
  import Bidang from "./Bidang.svelte";
  import ImporReferensi from "$lib/components/ImporReferensi.svelte";

  interface MasterProgram {
    id: number;
    kode: string;
    uraian: string;
    aktif: boolean;
  }

  interface MasterKegiatan {
    id: number;
    master_program_id: number;
    kode: string;
    uraian: string;
    aktif: boolean;
  }

  interface MasterSubKegiatan {
    id: number;
    master_kegiatan_id: number;
    kode: string;
    uraian: string;
    aktif: boolean;
    kinerja: string | null;
    indikator: string | null;
    satuan: string | null;
  }

  interface SumberDana {
    id: number;
    tahun_anggaran_id: number;
    kode: string;
    nama: string;
    dipakai: boolean;
  }

  interface Rekening {
    id: number;
    kode: string;
    uraian: string;
    level: number;
  }

  let tahunAktifId = $state(0);
  let tahunAktif = $state(0);
  let tahunDimuat = $state(false);
  let rekeningList = $state.raw<Rekening[]>([]);
  let showFormRekening = $state(false);
  let formRekening = $state({ kode: "", uraian: "" });
  let editRekeningId = $state<number | null>(null);
  let editRekeningUraian = $state("");
  let cariRekening = $state("");
  let submittingRekening = $state(false);
  let showImportRekening = $state(false);
  let importCsv = $state("");
  let importResult = $state("");
  let activeTab = $state<"program"|"bidang"|"sumber_dana"|"rekening">($page.url.searchParams.get("tab") === "bidang" ? "bidang" : "program");

  let programs = $state<MasterProgram[]>([]);
  let sumberDanaList = $state.raw<SumberDana[]>([]);
  let cariSD = $state("");
  /** Baris yang ditampilkan sekaligus; daftar rekening dari SIPD berisi ribuan */
  const BATAS = 200;
  let showFormSD = $state(false);
  let formSD = $state({ kode: "", nama: "" });
  let kegiatanMap = $state<Record<number, MasterKegiatan[]>>({});
  let subKegiatanMap = $state<Record<number, MasterSubKegiatan[]>>({});
  let expandedProgram = $state<number | null>(null);
  let expandedKegiatan = $state<number | null>(null);
  let loading = $state(true);

  // Form state
  let formProgram = $state({ kode: "", uraian: "" });
  let formKegiatan = $state({ master_program_id: 0, kode: "", uraian: "" });
  let formSubKegiatan = $state({ master_kegiatan_id: 0, kode: "", uraian: "" });
  let showFormProgram = $state(false);
  let showFormKegiatan = $state<number | null>(null);
  let showFormSubKegiatan = $state<number | null>(null);

  async function loadRekening() {
    try {
      rekeningList = await invoke<Rekening[]>("get_semua_rekening");
    } catch(e) { toast.error(String(e)); }
  }

  async function tambahRekening() {
    if (!formRekening.kode || !formRekening.uraian) return;
    submittingRekening = true;
    try {
      await invoke("cari_atau_buat_rekening", { kode: formRekening.kode, uraian: formRekening.uraian });
      formRekening = { kode: "", uraian: "" };
      showFormRekening = false;
      await loadRekening();
    } catch(e) { toast.error(String(e)); }
    finally { submittingRekening = false; }
  }

  async function importRekening() {
    if (!importCsv.trim()) return;
    submittingRekening = true;
    importResult = "";
    try {
      const { data, dilewati } = bacaRekening(importCsv);
      if (data.length === 0) {
        importResult = "Tidak ada rekening yang dikenali. Untuk sub kegiatan, pakai tab Program & Kegiatan.";
        return;
      }
      const count = await invoke<number>("import_rekening_bulk", { data });
      toast.success(`${count} rekening ditambah atau dinamai` + (dilewati ? `, ${dilewati} baris dilewati karena bukan rekening` : ""), 8000);
      importCsv = "";
      showImportRekening = false;
      await loadRekening();
    } catch(e) { importResult = String(e); }
    finally { submittingRekening = false; }
  }

  async function simpanEditRekening(id: number) {
    if (!editRekeningUraian.trim()) return;
    submittingRekening = true;
    try {
      await invoke("update_rekening_uraian", { id, uraian: editRekeningUraian });
      rekeningList = await invoke<Rekening[]>("get_semua_rekening");
      editRekeningId = null;
    } catch(e) { toast.error(String(e)); }
    finally { submittingRekening = false; }
  }

  async function hapusRekeningMaster(id: number) {
    if (!(await tanya("Hapus rekening ini dari master data?"))) return;
    try {
      await invoke("hapus_rekening", { id });
      await loadRekening();
    } catch(e) { toast.error(String(e)); }
  }

  let namaRekening = $derived(new Map(rekeningList.map(r => [r.kode, r.uraian])));
  let rekeningFiltered = $derived(
    cariRekening.length < 2 ? rekeningList :
    rekeningList.filter(r =>
      r.kode.toLowerCase().includes(cariRekening.toLowerCase()) ||
      r.uraian.toLowerCase().includes(cariRekening.toLowerCase())
    )
  );

  let sumberDanaFiltered = $derived.by(() => {
    const kata = cariSD.toLowerCase().split(/\s+/).filter(Boolean);
    return sumberDanaList
      .filter(d => kata.every(k => `${d.kode} ${d.nama}`.toLowerCase().includes(k)))
      .toSorted((a, b) => Number(b.dipakai) - Number(a.dipakai));
  });

  async function muatSumberDana() {
    if (tahunAktifId) sumberDanaList = await invoke<SumberDana[]>("get_sumber_dana", { tahunAnggaranId: tahunAktifId });
  }

  async function setelahImporReferensi() {
    lupakanPohon();
    await Promise.all([muatSumberDana(), loadPrograms(), loadRekening()]);
  }

  /** Kegiatan dan sub kegiatan dimuat ulang saat programnya dibuka lagi. */
  function lupakanPohon() {
    expandedProgram = null;
    expandedKegiatan = null;
    kegiatanMap = {};
    subKegiatanMap = {};
  }

  onMount(async () => {
    try {
      const tahunList = await invoke<any[]>("get_tahun_anggaran");
      const aktif = tahunList.find((t: any) => t.aktif);
      if (aktif) {
        [tahunAktifId, tahunAktif] = [aktif.id, aktif.tahun];
        await muatSumberDana();
      }
    } catch(e) { toast.error(String(e)); }
    tahunDimuat = true;
    await loadPrograms();
    await loadRekening();
  });

  async function loadPrograms() {
    loading = true;
    try {
      programs = await invoke<MasterProgram[]>("get_master_program");
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  }

  async function loadKegiatan(programId: number) {
    try {
      const list = await invoke<MasterKegiatan[]>("get_master_kegiatan", { masterProgramId: programId });
      kegiatanMap = { ...kegiatanMap, [programId]: list };
    } catch (e) {
      toast.error(String(e));
    }
  }

  async function loadSubKegiatan(kegiatanId: number) {
    try {
      const list = await invoke<MasterSubKegiatan[]>("get_master_sub_kegiatan", { masterKegiatanId: kegiatanId });
      subKegiatanMap = { ...subKegiatanMap, [kegiatanId]: list };
    } catch (e) {
      toast.error(String(e));
    }
  }

  async function toggleProgram(programId: number) {
    if (expandedProgram === programId) {
      expandedProgram = null;
      return;
    }
    expandedProgram = programId;
    expandedKegiatan = null;
    if (!kegiatanMap[programId]) await loadKegiatan(programId);
  }

  async function toggleKegiatan(kegiatanId: number) {
    if (expandedKegiatan === kegiatanId) {
      expandedKegiatan = null;
      return;
    }
    expandedKegiatan = kegiatanId;
    if (!subKegiatanMap[kegiatanId]) await loadSubKegiatan(kegiatanId);
  }

  async function tambahProgram() {
    if (!formProgram.kode || !formProgram.uraian) return;
    try {
      await invoke("tambah_master_program", { input: formProgram });
      formProgram = { kode: "", uraian: "" };
      showFormProgram = false;
      await loadPrograms();
    await loadRekening();
    } catch (e) {
      toast.error(String(e));
    }
  }

  async function tambahKegiatan(programId: number) {
    if (!formKegiatan.kode || !formKegiatan.uraian) return;
    try {
      await invoke("tambah_master_kegiatan", { input: { ...formKegiatan, master_program_id: programId } });
      formKegiatan = { master_program_id: 0, kode: "", uraian: "" };
      showFormKegiatan = null;
      await loadKegiatan(programId);
    } catch (e) {
      toast.error(String(e));
    }
  }

  async function tambahSubKegiatan(kegiatanId: number, programId: number) {
    if (!formSubKegiatan.kode || !formSubKegiatan.uraian) return;
    try {
      await invoke("tambah_master_sub_kegiatan", { input: { ...formSubKegiatan, master_kegiatan_id: kegiatanId } });
      formSubKegiatan = { master_kegiatan_id: 0, kode: "", uraian: "" };
      showFormSubKegiatan = null;
      await loadSubKegiatan(kegiatanId);
    } catch (e) {
      toast.error(String(e));
    }
  }

  async function toggleAktifProgram(id: number) {
    try {
      await invoke("toggle_master_program", { id });
      await loadPrograms();
    await loadRekening();
    } catch (e) { toast.error(String(e)); }
  }

  async function toggleAktifKegiatan(id: number, programId: number) {
    try {
      await invoke("toggle_master_kegiatan", { id });
      await loadKegiatan(programId);
    } catch (e) { toast.error(String(e)); }
  }

  async function tambahSumberDana() {
    if (!formSD.kode || !formSD.nama || !tahunAktifId) return;
    try {
      await invoke("tambah_sumber_dana", { input: { tahun_anggaran_id: tahunAktifId, kode: formSD.kode, nama: formSD.nama } });
      await muatSumberDana();
      formSD = { kode: "", nama: "" };
      showFormSD = false;
    } catch(e) { toast.error(String(e)); }
  }

  interface HasilImpor {
    program_baru: number;
    kegiatan_baru: number;
    sub_kegiatan_baru: number;
    dilengkapi: number;
    sama: number;
    perbedaan: { kode: string; kolom: string; lama: string; baru: string }[];
  }

  let imporPath = $state("");
  let pratinjau = $state<HasilImpor | null>(null);
  let imporTimpa = $state(false);
  let mengimpor = $state(false);

  async function pilihNomenklatur() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({ filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (typeof path !== "string") return;
      pratinjau = await invoke<HasilImpor>("periksa_nomenklatur", { filePath: path });
      imporPath = path;
      imporTimpa = false;
    } catch (e) { toast.error(String(e)); }
  }

  async function imporNomenklatur() {
    mengimpor = true;
    try {
      const h = await invoke<HasilImpor>("impor_nomenklatur", { filePath: imporPath, timpa: imporTimpa });
      pratinjau = null;
      lupakanPohon();
      await loadPrograms();
      toast.success(`Impor selesai: ${h.sub_kegiatan_baru} sub kegiatan baru, ${h.dilengkapi} dilengkapi`);
    } catch (e) { toast.error(String(e)); }
    finally { mengimpor = false; }
  }

  let editKinerjaId = $state<number | null>(null);
  let formKinerja = $state({ kinerja: "", indikator: "", satuan: "" });

  function mulaiEditKinerja(sub: MasterSubKegiatan) {
    editKinerjaId = sub.id;
    formKinerja = { kinerja: sub.kinerja ?? "", indikator: sub.indikator ?? "", satuan: sub.satuan ?? "" };
  }

  async function simpanKinerja(kegiatanId: number) {
    try {
      await invoke("update_kinerja_sub_kegiatan", { id: editKinerjaId, ...formKinerja });
      editKinerjaId = null;
      await loadSubKegiatan(kegiatanId);
    } catch (e) { toast.error(String(e)); }
  }

  async function toggleAktifSubKegiatan(id: number, kegiatanId: number) {
    try {
      await invoke("toggle_master_sub_kegiatan", { id });
      await loadSubKegiatan(kegiatanId);
    } catch (e) { toast.error(String(e)); }
  }
</script>

<div class="page-header">
  <h2>Master Data</h2>
  <p>Program, kegiatan, sub kegiatan, bidang, sumber dana, dan rekening yang dipakai saat menyusun anggaran.</p>
</div>

{#if $profilOpd !== undefined}
  <div class="card" style="padding:16px; margin-bottom:12px; display:flex; justify-content:space-between; align-items:center; gap:24px;">
    <div>
      <div style="font-size:13px; font-weight:600;">Profil OPD</div>
      <div style="font-size:12px; color:var(--text-2); margin-top:2px;">
        {#if $profilOpd}
          {namaLengkap($profilOpd)}{$profilOpd.singkatan ? ` (${$profilOpd.singkatan})` : ""}, bidang urusan {$profilOpd.bidang_urusan}
        {:else}
          Belum diisi. Dipakai di laporan, usulan SHS, dan impor nomenklatur.
        {/if}
      </div>
    </div>
    <button class="btn btn-ghost" onclick={() => bukaProfil().catch(e => toast.error(String(e)))}>{$profilOpd ? "Ubah" : "Isi profil"}</button>
  </div>
{/if}

{#if tahunDimuat}
  <ImporReferensi tahunId={tahunAktifId} tahun={tahunAktif} onselesai={setelahImporReferensi} />
{/if}

<!-- Tab switcher -->
<div style="display:flex; gap:0; border:1px solid var(--border); border-radius:8px; overflow:hidden; margin-bottom:24px; width:fit-content;">
  <button
    style="padding:8px 20px; font-size:12px; font-weight:600; border:none; cursor:pointer; font-family:inherit; background:{activeTab === 'program' ? 'var(--accent)' : 'transparent'}; color:{activeTab === 'program' ? 'var(--on-accent)' : 'var(--text-2)'}; "
    onclick={() => activeTab = 'program'}
  >Program & Kegiatan</button>
  <button
    style="padding:8px 20px; font-size:12px; font-weight:600; border:none; cursor:pointer; font-family:inherit; background:{activeTab === 'bidang' ? 'var(--accent)' : 'transparent'}; color:{activeTab === 'bidang' ? 'var(--on-accent)' : 'var(--text-2)'}; border-left:1px solid var(--border);"
    onclick={() => activeTab = 'bidang'}
  >Bidang</button>
  <button
    style="padding:8px 20px; font-size:12px; font-weight:600; border:none; cursor:pointer; font-family:inherit; background:{activeTab === 'sumber_dana' ? 'var(--accent)' : 'transparent'}; color:{activeTab === 'sumber_dana' ? 'var(--on-accent)' : 'var(--text-2)'}; border-left:1px solid var(--border);"
    onclick={() => activeTab = 'sumber_dana'}
  >Sumber Dana</button>
  <button
    style="padding:8px 20px; font-size:12px; font-weight:600; border:none; cursor:pointer; font-family:inherit; background:{activeTab === 'rekening' ? 'var(--accent)' : 'transparent'}; color:{activeTab === 'rekening' ? 'var(--on-accent)' : 'var(--text-2)'}; border-left:1px solid var(--border);"
    onclick={() => activeTab = 'rekening'}
  >Rekening {rekeningList.length > 0 ? '(' + tulisAngka(rekeningList.length) + ')' : ''}</button>
</div>

{#if activeTab === 'program'}
<div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:16px;">
  <span style="font-size:13px; color:var(--text-3);">{programs.length} program terdaftar{tahunAktif ? `. Perubahan nama dan indikator berlaku untuk ${tahunAktif}, tahun lain tetap` : ""}</span>
  <div style="display:flex; gap:8px;">
    <button class="btn btn-ghost" onclick={pilihNomenklatur}>Impor Nomenklatur (CSV)</button>
    <button class="btn btn-primary" onclick={() => showFormProgram = !showFormProgram}>+ Tambah Program</button>
  </div>
</div>

{#if pratinjau}
  <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent); font-size:13px;">
    <div style="font-weight:600; margin-bottom:8px;">Hasil pemeriksaan file, belum ada yang disimpan</div>
    <ul style="margin:0 0 12px; padding-left:18px; color:var(--text-2);">
      <li>Baru: {pratinjau.program_baru} program, {pratinjau.kegiatan_baru} kegiatan, {pratinjau.sub_kegiatan_baru} sub kegiatan</li>
      <li>Dilengkapi kinerja, indikator, atau satuannya: {pratinjau.dilengkapi} sub kegiatan</li>
      <li>Sudah sama: {pratinjau.sama} sub kegiatan</li>
      <li>Isian yang berbeda dari file: {pratinjau.perbedaan.length}</li>
    </ul>
    {#if pratinjau.perbedaan.length > 0}
      <div style="max-height:240px; overflow:auto; border:1px solid var(--border); border-radius:6px; margin-bottom:12px;">
        <table style="width:100%; border-collapse:collapse; font-size:12px;">
          <thead>
            <tr style="text-align:left; color:var(--text-3);">
              <th style="padding:6px 10px;">Kode</th><th style="padding:6px 10px;">Kolom</th>
              <th style="padding:6px 10px;">Di Aerarium</th><th style="padding:6px 10px;">Di file</th>
            </tr>
          </thead>
          <tbody>
            {#each pratinjau.perbedaan as p}
              <tr style="border-top:1px solid var(--border);">
                <td style="padding:6px 10px; white-space:nowrap;">{p.kode}</td><td style="padding:6px 10px;">{p.kolom}</td>
                <td style="padding:6px 10px;">{p.lama}</td><td style="padding:6px 10px;">{p.baru}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <label style="display:flex; gap:8px; align-items:center; margin-bottom:12px; cursor:pointer;">
        <input type="checkbox" bind:checked={imporTimpa} />
        Ganti isian yang berbeda dengan isi file{tahunAktif ? `, untuk tahun ${tahunAktif} saja` : ""}
      </label>
    {/if}
    <div style="display:flex; gap:8px;">
      <button class="btn btn-primary" disabled={mengimpor} onclick={imporNomenklatur}>Impor</button>
      <button class="btn btn-ghost" onclick={() => pratinjau = null}>Batal</button>
    </div>
  </div>
{/if}

{#if showFormProgram}
  <div class="card" style="padding:16px; margin-bottom:16px; display:flex; gap:10px; align-items:flex-end;">
    <div style="flex:0 0 160px;">
      <div class="label">Kode</div>
        <input class="input" aria-label="Kode" bind:value={formProgram.kode} placeholder="1.02.02" />
    </div>
    <div style="flex:1;">
      <div class="label">Uraian</div>
        <input class="input" aria-label="Uraian" bind:value={formProgram.uraian} placeholder="Nama program..." />
    </div>
    <button class="btn btn-primary" onclick={tambahProgram}>Simpan</button>
    <button class="btn btn-ghost" onclick={() => showFormProgram = false}>Batal</button>
  </div>
{/if}

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if programs.length === 0}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3);">Belum ada program. Isi Profil OPD, lalu impor nomenklatur dari SIPD atau tambah program dari Renstra/Renja.</p>
  </div>
{:else}
  <div style="display:flex; flex-direction:column; gap:8px;">
    {#each programs as prog}
      <div class="card">
        <!-- Program Row -->
        <div style="display:flex; align-items:center; gap:10px; padding:12px 16px;">
          <button class="lipat" aria-expanded={expandedProgram === prog.id} onclick={() => toggleProgram(prog.id)}>
            <span style="font-size:12px; color:var(--text-3); width:16px;">{expandedProgram === prog.id ? "▾" : "▸"}</span>
            <span style="font-size:12px; font-weight:600; color:var(--text-3); min-width:100px;">{prog.kode}</span>
            <span style="font-size:13px; font-weight:600; color:var(--text); flex:1;">{prog.uraian}</span>
          </button>
          <button
            class="btn btn-ghost" style="font-size:12px; padding:3px 10px;"
            onclick={() => toggleAktifProgram(prog.id)}
          >{prog.aktif ? "Nonaktifkan" : "Aktifkan"}</button>
          {#if !prog.aktif}
            <span style="font-size:12px; color:var(--text-3); background:var(--surface-2); padding:2px 8px; border-radius:4px;">nonaktif</span>
          {/if}
        </div>

        <!-- Kegiatan List -->
        {#if expandedProgram === prog.id}
          <div style="border-top:1px solid var(--border); padding:8px 16px 8px 40px;">
            {#each (kegiatanMap[prog.id] || []) as keg}
              <div style="margin-bottom:4px;">
                <div style="display:flex; align-items:center; gap:10px; padding:8px 12px; border-radius:6px; background:var(--surface-2);">
          <button class="lipat" aria-expanded={expandedKegiatan === keg.id} onclick={() => toggleKegiatan(keg.id)}>
            <span style="font-size:12px; color:var(--text-3); width:16px;">{expandedKegiatan === keg.id ? "▾" : "▸"}</span>
            <span style="font-size:12px; font-weight:600; color:var(--text-3); min-width:120px;">{keg.kode}</span>
            <span style="font-size:12px; font-weight:600; color:var(--text); flex:1;">{keg.uraian}</span>
          </button>
                  <button
                    class="btn btn-ghost" style="font-size:12px; padding:2px 8px;"
                    onclick={() => toggleAktifKegiatan(keg.id, prog.id)}
                  >{keg.aktif ? "Nonaktifkan" : "Aktifkan"}</button>
                  {#if !keg.aktif}
                    <span style="font-size:12px; color:var(--text-3);">nonaktif</span>
                  {/if}
                </div>

                <!-- Sub Kegiatan List -->
                {#if expandedKegiatan === keg.id}
                  <div style="padding:6px 0 6px 32px;">
                    {#each (subKegiatanMap[keg.id] || []) as sub}
                      <div style="display:flex; align-items:center; gap:10px; padding:6px 12px; border-radius:4px;">
                        <span style="font-size:12px; color:var(--text-3); min-width:140px;">{sub.kode}</span>
                        <div style="flex:1;">
                          <div style="font-size:12px; color:var(--text);">{sub.uraian}</div>
                          {#if sub.indikator || sub.satuan}
                            <div style="font-size:12px; color:var(--text-3); margin-top:2px;">{sub.indikator ?? "—"} ({sub.satuan ?? "satuan kosong"})</div>
                          {/if}
                        </div>
                        <button class="btn btn-ghost" style="font-size:12px; padding:2px 8px;" onclick={() => mulaiEditKinerja(sub)}>Ubah kinerja</button>
                        <button
                          class="btn btn-ghost" style="font-size:12px; padding:2px 8px;"
                          onclick={() => toggleAktifSubKegiatan(sub.id, keg.id)}
                        >{sub.aktif ? "Nonaktifkan" : "Aktifkan"}</button>
                        {#if !sub.aktif}
                          <span style="font-size:12px; color:var(--text-3);">nonaktif</span>
                        {/if}
                      </div>
                      {#if editKinerjaId === sub.id}
                        <div style="display:flex; gap:8px; flex-wrap:wrap; align-items:flex-end; padding:4px 12px 12px 162px;">
                          <label style="flex:1 1 100%;"><span class="label">Kinerja</span><input class="input" style="font-size:12px;" bind:value={formKinerja.kinerja} /></label>
                          <label style="flex:1;"><span class="label">Indikator</span><input class="input" style="font-size:12px;" bind:value={formKinerja.indikator} /></label>
                          <label style="flex:0 0 140px;"><span class="label">Satuan</span><input class="input" style="font-size:12px;" bind:value={formKinerja.satuan} /></label>
                          <button class="btn btn-primary" style="font-size:12px;" onclick={() => simpanKinerja(keg.id)}>Simpan</button>
                          <button class="btn btn-ghost" style="font-size:12px;" onclick={() => editKinerjaId = null}>Batal</button>
                        </div>
                      {/if}
                    {/each}

                    <!-- Form tambah sub kegiatan -->
                    {#if showFormSubKegiatan === keg.id}
                      <div style="display:flex; gap:8px; align-items:flex-end; padding:8px 12px; margin-top:4px;">
                        <div style="flex:0 0 160px;">
                          <input class="input" style="font-size:12px;" bind:value={formSubKegiatan.kode} placeholder="Kode sub kegiatan" />
                        </div>
                        <div style="flex:1;">
                          <input class="input" style="font-size:12px;" bind:value={formSubKegiatan.uraian} placeholder="Uraian sub kegiatan..." />
                        </div>
                        <button class="btn btn-primary" style="font-size:12px;" onclick={() => tambahSubKegiatan(keg.id, prog.id)}>Simpan</button>
                        <button class="btn btn-ghost" style="font-size:12px;" onclick={() => showFormSubKegiatan = null}>Batal</button>
                      </div>
                    {:else}
                      <button class="btn btn-ghost" style="font-size:12px; margin-top:4px;" onclick={() => { showFormSubKegiatan = keg.id; formSubKegiatan = { master_kegiatan_id: keg.id, kode: "", uraian: "" }; }}>+ Sub Kegiatan</button>
                    {/if}
                  </div>
                {/if}
              </div>
            {/each}

            <!-- Form tambah kegiatan -->
            {#if showFormKegiatan === prog.id}
              <div style="display:flex; gap:8px; align-items:flex-end; padding:8px 0; margin-top:4px;">
                <div style="flex:0 0 160px;">
                  <input class="input" style="font-size:12px;" bind:value={formKegiatan.kode} placeholder="Kode kegiatan" />
                </div>
                <div style="flex:1;">
                  <input class="input" style="font-size:12px;" bind:value={formKegiatan.uraian} placeholder="Uraian kegiatan..." />
                </div>
                <button class="btn btn-primary" style="font-size:12px;" onclick={() => tambahKegiatan(prog.id)}>Simpan</button>
                <button class="btn btn-ghost" style="font-size:12px;" onclick={() => showFormKegiatan = null}>Batal</button>
              </div>
            {:else}
              <button class="btn btn-ghost" style="font-size:12px; margin-top:8px;" onclick={() => { showFormKegiatan = prog.id; formKegiatan = { master_program_id: prog.id, kode: "", uraian: "" }; }}>+ Kegiatan</button>
            {/if}
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}

{/if}

{#if activeTab === 'bidang' && tahunDimuat}
  <Bidang tahunId={tahunAktifId} tahun={tahunAktif} />
{/if}

{#if activeTab === 'sumber_dana'}
<div>
  <div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:12px;">
    <div>
      <span class="label">Sumber Dana</span>
      <span style="font-size:12px; color:var(--text-3); margin-left:8px;">per tahun anggaran aktif</span>
    </div>
    <button class="btn btn-primary" style="font-size:12px;" onclick={() => showFormSD = !showFormSD}>+ Tambah Sumber Dana</button>
  </div>

  {#if showFormSD}
    <div class="card" style="padding:16px; margin-bottom:12px; display:flex; gap:10px; align-items:flex-end; max-width:560px;">
      <div style="flex:0 0 140px;">
        <div class="label" style="display:block; margin-bottom:6px;">Kode</div>
        <input class="input" aria-label="Kode" bind:value={formSD.kode} placeholder="APBD / DAK / ..." />
      </div>
      <div style="flex:1;">
        <div class="label" style="display:block; margin-bottom:6px;">Nama</div>
        <input class="input" aria-label="Nama" bind:value={formSD.nama} placeholder="Dana Alokasi Khusus" />
      </div>
      <button class="btn btn-primary" onclick={tambahSumberDana}>Simpan</button>
      <button class="btn btn-ghost" onclick={() => showFormSD = false}>Batal</button>
    </div>
  {/if}

  {#if !tahunAktifId}
    <p style="font-size:12px; color:var(--text-3);">Belum ada tahun anggaran aktif.</p>
  {:else if sumberDanaList.length === 0}
    <div class="card" style="padding:24px; text-align:center;">
      <p style="font-size:12px; color:var(--text-3);">Belum ada sumber dana untuk tahun ini.</p>
    </div>
  {:else}
    <div style="margin-bottom:12px; max-width:360px;">
      <input class="input" aria-label="Cari sumber dana" bind:value={cariSD} placeholder="Cari kode atau nama..." />
    </div>
    <div class="card">
      {#each sumberDanaFiltered.slice(0, BATAS) as sd, i (sd.id)}
        <div style="display:flex; align-items:center; gap:12px; padding:12px 20px; {i < Math.min(sumberDanaFiltered.length, BATAS) - 1 ? 'border-bottom:1px solid var(--border);' : ''}">
          <span style="font-size:12px; font-weight:600; font-family:monospace; color:var(--text-3); min-width:100px;">{sd.kode}</span>
          <span style="font-size:13px; color:var(--text); flex:1;">{sd.nama}</span>
          {#if sd.dipakai}<span style="font-size:12px; color:var(--text-2);">dipakai</span>{/if}
        </div>
      {/each}
    </div>
    {#if sumberDanaFiltered.length > BATAS}
      <p style="font-size:12px; color:var(--text-2); margin-top:8px;">Tampil {BATAS} dari {tulisAngka(sumberDanaFiltered.length)}. Cari kode atau nama untuk mempersempit.</p>
    {/if}
  {/if}
</div>

{/if}

{#if activeTab === 'rekening'}
<div>
  <div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:12px;">
    <div>
      <span class="label">Rekening</span>
      <span style="font-size:12px; color:var(--text-3); margin-left:8px;">daftar bawaan dan yang pernah dipakai{tahunAktif ? `. Perubahan nama berlaku untuk ${tahunAktif}, tahun lain tetap` : ""}</span>
    </div>
    <div style="display:flex; gap:8px;">
      <button class="btn btn-ghost" style="font-size:12px;" onclick={() => { showImportRekening = !showImportRekening; showFormRekening = false; }}>Impor CSV</button>
      <button class="btn btn-primary" style="font-size:12px;" onclick={() => { showFormRekening = !showFormRekening; showImportRekening = false; }}>+ Tambah Rekening</button>
    </div>
  </div>

  {#if showImportRekening}
    <div class="card" style="padding:16px; margin-bottom:12px; max-width:640px;">
      <div style="font-size:12px; color:var(--text-3); margin-bottom:10px;">
        Tempel data dari Excel dengan format <code style="background:var(--surface-2); padding:1px 6px; border-radius:3px;">kode,uraian</code> per baris. Pemisah bisa koma, titik koma, atau tab.
      </div>
      <textarea
        class="input"
        style="width:100%; height:160px; font-family:monospace; font-size:12px; resize:vertical;"
        bind:value={importCsv}
        placeholder="5.1.02.01.001,Belanja Alat Tulis Kantor&#10;5.1.02.01.002,Belanja Kertas dan Bahan Cetak&#10;..."
      ></textarea>
      <div style="display:flex; gap:8px; margin-top:10px; align-items:center;">
        <button class="btn btn-primary" onclick={importRekening} disabled={submittingRekening || !importCsv.trim()}>
          {submittingRekening ? 'Mengimpor...' : 'Impor'}
        </button>
        <button class="btn btn-ghost" onclick={() => { showImportRekening = false; importCsv = ''; importResult = ''; }}>Batal</button>
        {#if importResult}
          <span style="font-size:12px; color:var(--text-2);">{importResult}</span>
        {/if}
      </div>
    </div>
  {/if}

  {#if showFormRekening}
    <div class="card" style="padding:16px; margin-bottom:12px; display:flex; gap:10px; align-items:flex-end; max-width:640px;">
      <div style="flex:0 0 180px;">
        <div class="label" style="display:block; margin-bottom:6px;">Kode Rekening</div>
        <input class="input" aria-label="Kode Rekening" bind:value={formRekening.kode} placeholder="5.1.02.01.001" autofocus />
      </div>
      <div style="flex:1;">
        <div class="label" style="display:block; margin-bottom:6px;">Uraian</div>
        <input class="input" aria-label="Uraian" bind:value={formRekening.uraian} placeholder="Belanja Bahan Habis Pakai..." />
      </div>
      <button class="btn btn-primary" onclick={tambahRekening} disabled={submittingRekening || !formRekening.kode || !formRekening.uraian}>
        {submittingRekening ? '...' : 'Simpan'}
      </button>
      <button class="btn btn-ghost" onclick={() => showFormRekening = false}>Batal</button>
    </div>
  {/if}

  <!-- Search -->
  {#if rekeningList.length > 0}
    <div style="margin-bottom:12px; max-width:360px;">
      <input class="input" bind:value={cariRekening} placeholder="Cari kode atau uraian..." />
    </div>
  {/if}

  {#if rekeningList.length === 0}
    <div class="card" style="padding:24px; text-align:center;">
      <p style="font-size:12px; color:var(--text-3);">Belum ada rekening. Rekening akan otomatis tersimpan saat dipakai, atau tambah manual di sini.</p>
    </div>
  {:else}
    <div class="card" style="overflow:hidden;">
      <table style="width:100%; border-collapse:collapse; font-size:12px;">
        <thead>
          <tr style="background:var(--surface-2); border-bottom:1px solid var(--border);">
            <th style="text-align:left; padding:10px 16px; color:var(--text-3); font-weight:600; width:180px;">Kode</th>
            <th style="text-align:left; padding:10px 16px; color:var(--text-3); font-weight:600;">Uraian</th>
            <th style="padding:10px 16px; width:150px;"></th>
          </tr>
        </thead>
        <tbody>
          {#each rekeningFiltered.slice(0, BATAS) as rek, i (rek.id)}
            <tr style="border-bottom:{i < Math.min(rekeningFiltered.length, BATAS) - 1 ? '1px solid var(--border)' : 'none'};">
              <td style="padding:10px 16px; font-family:monospace; color:var(--text-3); font-weight:600;"><a href="/kode?kode={rek.kode}" title="Lihat kode barang dan SHS terkait">{rek.kode}</a></td>
              <td style="padding:10px 16px; color:var(--text);">
                {#if editRekeningId === rek.id}
                  <input class="input" style="font-size:12px;" bind:value={editRekeningUraian}
                    onkeydown={(e) => { if (e.key === 'Enter') simpanEditRekening(rek.id); if (e.key === 'Escape') editRekeningId = null; }}
                    autofocus />
                {:else}
                  {#if rek.uraian === rek.kode}
                    <span style="color:var(--text-3);">(nama belum ada)</span>
                  {:else}
                    {rek.uraian}
                  {/if}
                  {#if rek.kode.includes(".")}
                    <div style="font-size:12px; color:var(--text-2); margin-top:2px;">{indukRekening(rek.kode, namaRekening)}</div>
                  {/if}
                {/if}
              </td>
              <td style="padding:10px 16px; text-align:right;">
                <div style="display:flex; gap:4px; justify-content:flex-end;">
                  {#if editRekeningId === rek.id}
                    <button onclick={() => simpanEditRekening(rek.id)} disabled={submittingRekening} class="btn btn-primary" style="font-size:12px;">Simpan</button>
                    <button onclick={() => editRekeningId = null} class="btn btn-ghost" style="font-size:12px;">Batal</button>
                  {:else}
                    <button onclick={() => { editRekeningId = rek.id; editRekeningUraian = rek.uraian; }} class="btn btn-ghost" style="font-size:12px;">Ubah</button>
                    <button onclick={() => hapusRekeningMaster(rek.id)} class="btn btn-ghost" style="font-size:12px;">Hapus</button>
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if rekeningFiltered.length > BATAS}
      <p style="font-size:12px; color:var(--text-2); margin-top:8px;">Tampil {BATAS} dari {tulisAngka(rekeningFiltered.length)}. Cari kode atau uraian untuk mempersempit.</p>
    {/if}
  {/if}
</div>
{/if}

<style>
  .lipat {
    display: flex; flex: 1; align-items: center; gap: 10px; min-width: 0; padding: 0; border: none;
    background: none; color: inherit; font: inherit; text-align: left; cursor: pointer;
  }
</style>
