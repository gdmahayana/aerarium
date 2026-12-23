<script lang="ts">
  import { tanya } from "$lib/stores/confirm";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import { ujiCobaAktif, type Rekam } from "$lib/stores/ruang-kerja";
  import { adalahPergeseran, barisDasar, type Penetapan, type SuratEdaran } from "$lib/tag";
  import BeriTag from "$lib/components/BeriTag.svelte";
  import CatatPergeseran from "$lib/components/CatatPergeseran.svelte";
  import KartuPergeseran from "$lib/components/KartuPergeseran.svelte";
  import LencanaTag from "$lib/components/LencanaTag.svelte";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran {
    id: number;
    tahun_anggaran_id: number;
    tahap: string;
    catatan: string | null;
    created_at: string;
  }
  interface AnggaranSubKegiatan {
    id: number;
    anggaran_id: number;
    master_sub_kegiatan_id: number;
    pagu: number;
  }

  const tahapConfig: Record<string, { label: string; warna: string; deskripsi: string }> = {
    bebas:     { label: "Bebas", warna: "#6b7280", deskripsi: "Tahap awal — eksplorasi bebas, SHS rencana atau resmi" },
    ppas:      { label: "PPAS", warna: "#2563eb", deskripsi: "SE sudah terbit, pagu mulai terikat" },
    rka:       { label: "RKA", warna: "#7c3aed", deskripsi: "RKA final, siap disampaikan ke TAPD" },
    perubahan: { label: "Perubahan", warna: "#b45309", deskripsi: "Siklus perubahan APBD" },
  };

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let anggaran = $state<Anggaran | null>(null);
  let suratEdaran = $state<SuratEdaran[]>([]);
  let penetapan = $state<Penetapan[]>([]);
  let summary = $state<[number, number, number] | null>(null);
  let rekamList = $state<Rekam[]>([]);
  let pesanRekam = $state("");
  let tampilSemuaRekam = $state(false);

  const jenisRekamConfig: Record<string, { label: string; warna: string }> = {
    manual:    { label: "Manual",    warna: "#0369a1" },
    otomatis:  { label: "Otomatis",  warna: "#6b7280" },
    penetapan: { label: "Penetapan", warna: "#065f46" },
  };
  let loading = $state(true);
  let showFormSE = $state(false);
  let formTag = $state<{ rekam?: Rekam; ubah?: Penetapan } | null>(null);
  let submitting = $state(false);

  let formSE = $state({ jenis: "normal", nomor: "", tanggal: "", catatan: "" });

  onMount(async () => {
    try {
      const list = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = list.find(t => t.aktif) || null;
      if (tahunAktif) await muat();
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    if (!tahunAktif) return;
    [anggaran, summary] = await Promise.all([
      invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahunAktif.id }),
      invoke<[number, number, number]>("get_dashboard_summary", { tahunAnggaranId: tahunAktif.id }),
    ]);
    if (anggaran) {
      [suratEdaran, penetapan, rekamList] = await Promise.all([
        invoke<SuratEdaran[]>("get_surat_edaran", { anggaranId: anggaran.id }),
        invoke<Penetapan[]>("get_penetapan", { anggaranId: anggaran.id }),
        invoke<Rekam[]>("get_rekam", { anggaranId: anggaran.id }),
      ]);
    }
  }

  async function updateTahap(tahap: string) {
    if (!anggaran) return;
    try {
      if (anggaran.tahap === tahap) return;
      await invoke("update_tahap_anggaran", { id: anggaran.id, tahap });
      anggaran = { ...anggaran, tahap };
      rekamList = await invoke<Rekam[]>("get_rekam", { anggaranId: anggaran.id });
      toast.success("Tahap diperbarui · kondisi saat ini direkam otomatis");
    } catch(e) { toast.error(String(e)); }
  }

  async function buatSE() {
    if (!anggaran || !formSE.nomor || !formSE.tanggal) return;
    submitting = true;
    try {
      await invoke("buat_surat_edaran", {
        input: { anggaran_id: anggaran.id, jenis: formSE.jenis, nomor: formSE.nomor, tanggal: formSE.tanggal, catatan: formSE.catatan || null }
      });
      formSE = { jenis: "normal", nomor: "", tanggal: "", catatan: "" };
      showFormSE = false;
      await muat();
      toast.success("Surat Edaran berhasil ditambahkan");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapusSE(id: number) {
    if (!(await tanya("Hapus Surat Edaran ini?"))) return;
    try {
      await invoke("hapus_surat_edaran", { id });
      await muat();
    } catch(e) { toast.error(String(e)); }
  }

  async function buatRekam() {
    if (!anggaran || !pesanRekam.trim()) return;
    submitting = true;
    try {
      await invoke("rekam", { anggaranId: anggaran.id, pesan: pesanRekam.trim() });
      pesanRekam = "";
      rekamList = await invoke<Rekam[]>("get_rekam", { anggaranId: anggaran.id });
      toast.success("Kondisi anggaran direkam");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  function formatSelisih(n: number) {
    if (Math.abs(n) < 0.5) return "tidak berubah";
    return (n > 0 ? "+" : "−") + formatRp(Math.abs(n)).replace(/^Rp\s?/, "Rp ");
  }

  let rekamCabang = $derived(rekamList.filter(r => r.uji_coba_id === ($ujiCobaAktif?.id ?? null)));
  let rekamTampil = $derived(tampilSemuaRekam ? rekamCabang : rekamCabang.slice(0, 8));

</script>

<div class="page-header">
  <h2>Anggaran</h2>
  <p>Ruang kerja penyusunan anggaran tahun aktif</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif}
  <div class="card" style="padding:48px; text-align:center; max-width:400px; margin:60px auto;">
    <p style="font-size:13px; color:var(--text-2); margin-bottom:16px;">Belum ada tahun anggaran aktif.</p>
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else if anggaran}
  <!-- Summary cards -->
  <div style="display:grid; grid-template-columns:repeat(3,1fr); gap:12px; margin-bottom:24px;">
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px;">Total Pagu</div>
      <div style="font-size:18px; font-weight:700;">{summary ? formatRp(summary[0]) : "—"}</div>
    </div>
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px;">Total Rincian</div>
      <div style="font-size:18px; font-weight:700;">{summary ? formatRp(summary[1]) : "—"}</div>
    </div>
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px;">Sub Kegiatan</div>
      <div style="font-size:18px; font-weight:700;">{summary ? summary[2] : "—"}</div>
    </div>
  </div>

  <!-- Tahap -->
  <div class="card" style="padding:16px; margin-bottom:16px;">
    <div style="display:flex; align-items:center; gap:12px; flex-wrap:wrap;">
      <div style="font-size:12px; font-weight:600; color:var(--text-2);">Tahap:</div>
      {#each Object.entries(tahapConfig) as [key, cfg]}
        <button
          onclick={() => updateTahap(key)}
          style="font-size:12px; font-weight:600; padding:4px 14px; border-radius:20px; border:2px solid {anggaran.tahap === key ? cfg.warna : 'var(--border)'}; background:{anggaran.tahap === key ? cfg.warna : 'transparent'}; color:{anggaran.tahap === key ? '#fff' : 'var(--text-3)'}; cursor:pointer;"
        >{cfg.label}</button>
      {/each}
      <span style="font-size:11px; color:var(--text-3); margin-left:8px;">{tahapConfig[anggaran.tahap]?.deskripsi}</span>
    </div>
  </div>

  <KartuPergeseran anggaranId={anggaran.id} {penetapan} />

  <!-- Dua kolom: SE dan Penetapan -->
  <div style="display:grid; grid-template-columns:1fr 1fr; gap:16px; margin-bottom:24px;">
    <!-- Surat Edaran -->
    <div class="card" style="padding:16px;">
      <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:12px;">
        <div style="font-size:13px; font-weight:600;">Surat Edaran <span style="font-size:11px; color:var(--text-3); font-weight:400;">(acuan plafon)</span></div>
        <button onclick={() => showFormSE = !showFormSE} class="btn btn-primary" style="font-size:11px;">+ Tambah SE</button>
      </div>
      {#if showFormSE}
        <div style="background:var(--surface-2); border-radius:8px; padding:12px; margin-bottom:12px;">
          <div style="display:flex; gap:8px; flex-wrap:wrap; margin-bottom:8px;">
            <select class="input" style="width:120px;" bind:value={formSE.jenis}>
              <option value="normal">Normal</option>
              <option value="perubahan">Perubahan</option>
            </select>
            <input class="input" style="flex:1; min-width:140px;" bind:value={formSE.nomor} placeholder="Nomor SE..." />
            <input class="input" type="date" bind:value={formSE.tanggal} />
          </div>
          <input class="input" style="width:100%; margin-bottom:8px;" bind:value={formSE.catatan} placeholder="Catatan (opsional)..." />
          <div style="display:flex; gap:8px;">
            <button onclick={buatSE} disabled={submitting || !formSE.nomor || !formSE.tanggal} class="btn btn-primary" style="font-size:11px;">Simpan</button>
            <button onclick={() => showFormSE = false} class="btn btn-ghost" style="font-size:11px;">Batal</button>
          </div>
        </div>
      {/if}
      {#if suratEdaran.length === 0}
        <p style="font-size:12px; color:var(--text-3);">Belum ada SE. Tambahkan saat SE dari Kepala Daerah terbit.</p>
      {:else}
        {#each suratEdaran as se}
          <div style="display:flex; align-items:center; gap:8px; padding:8px 0; border-bottom:1px solid var(--border);">
            <span style="font-size:10px; font-weight:700; padding:2px 6px; border-radius:3px; background:{se.jenis === 'perubahan' ? '#92400e' : '#1e3a5f'}; color:#fff;">{se.jenis === 'perubahan' ? 'PERUBAHAN' : 'NORMAL'}</span>
            <div style="flex:1;">
              <div style="font-size:12px; font-weight:600;">{se.nomor}</div>
              <div style="font-size:11px; color:var(--text-3);">{se.tanggal}</div>
            </div>
            <button onclick={() => hapusSE(se.id)} class="btn btn-ghost" style="font-size:11px; color:var(--text-3);">Hapus</button>
          </div>
        {/each}
      {/if}
    </div>

    <!-- Tag resmi -->
    <div class="card" style="padding:16px;">
      <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:12px;">
        <div style="font-size:13px; font-weight:600;">Tag Resmi <span style="font-size:11px; color:var(--text-3); font-weight:400;">(hanya yang berdasar hukum)</span></div>
        <button onclick={() => formTag = {}} class="btn btn-primary" style="font-size:11px;">+ Beri Tag</button>
      </div>
      {#each penetapan.toReversed() as p (p.id)}
        <div style="display:flex; align-items:flex-start; gap:8px; padding:8px 0; border-bottom:1px solid var(--border);">
          <LencanaTag tag={p} />
          <div style="flex:1; min-width:0; overflow-wrap:anywhere;">
            {#if p.jenis === "DPA" || p.jenis === "DPPA" || (p.nomor && adalahPergeseran(p))}
              <div style="font-size:12px; font-weight:600;">{p.nomor || "(tanpa nomor)"}</div>
            {/if}
            {#each barisDasar(p) as baris}
              <div style="font-size:11px; color:var(--text-2);">{baris}</div>
            {/each}
            {#if p.kurang.length}
              <div style="font-size:11px; color:#d97706;">Dasar hukum belum lengkap</div>
            {/if}
          </div>
          <button onclick={() => formTag = { ubah: p }} class="btn btn-ghost" style="font-size:11px;">{p.kurang.length ? "Lengkapi" : "Perbaiki"}</button>
        </div>
      {:else}
        <p style="font-size:12px; color:var(--text-3);">Belum ada tag. Beri tag saat RKA, APBD, DPA, atau DPPA sudah punya dasar hukumnya.</p>
      {/each}
    </div>
  </div>

  <!-- Riwayat Rekam -->
  <div class="card" style="padding:16px; margin-bottom:24px;">
    <div style="display:flex; align-items:baseline; justify-content:space-between; gap:12px; margin-bottom:12px; flex-wrap:wrap;">
      <div style="font-size:13px; font-weight:600;">Riwayat Rekam <span style="font-size:11px; color:var(--text-3); font-weight:400;">(titik simpan — salinan penuh, tidak bisa diubah)</span></div>
      <div style="font-size:11px; color:var(--text-3);">{rekamCabang.length} rekam</div>
    </div>

    <div style="display:flex; gap:8px; margin-bottom:12px;">
      <input
        class="input" style="flex:1;"
        bind:value={pesanRekam}
        placeholder="Catatan rekam, mis. sebelum asistensi TAPD, setelah rasionalisasi pagu..."
        onkeydown={(e) => { if (e.key === 'Enter') buatRekam(); }}
      />
      <button onclick={buatRekam} disabled={submitting || !pesanRekam.trim()} class="btn btn-primary" style="white-space:nowrap;">● Rekam</button>
    </div>

    {#if rekamCabang.length === 0}
      <p style="font-size:12px; color:var(--text-3); margin:0;">Belum ada rekam. Rekam dibuat manual di sini, dan otomatis setiap ganti tahap atau saat memberi tag.</p>
    {:else}
      <div style="display:flex; flex-direction:column;">
        {#each rekamTampil as r, i}
          {@const cfg = jenisRekamConfig[r.jenis]}
          {@const sebelum = rekamCabang[rekamCabang.indexOf(r) + 1]}
          <div style="display:flex; gap:12px; padding:10px 0; border-top:{i === 0 ? 'none' : '1px solid var(--border)'};">
            <div style="padding-top:2px;">
              <span style="font-size:10px; font-weight:700; padding:2px 6px; border-radius:3px; background:{cfg.warna}; color:#fff; white-space:nowrap;">{cfg.label}</span>
            </div>
            <div style="flex:1; min-width:0;">
              <div style="font-size:13px; font-weight:600; color:var(--text); display:flex; align-items:center; gap:6px; flex-wrap:wrap;">
                {r.pesan ?? "(tanpa pesan)"}
                {#each penetapan.filter(p => p.rekam_id === r.id) as p (p.id)}<LencanaTag tag={p} />{/each}
              </div>
              <div style="font-size:11px; color:var(--text-3); margin-top:2px;">
                {formatWaktu(r.created_at)} {#if r.tahap}· tahap {tahapConfig[r.tahap]?.label ?? r.tahap}{/if} · {r.ringkasan.jumlah_sub_kegiatan} sub kegiatan · {r.ringkasan.jumlah_item} item
              </div>
            </div>
            <div style="text-align:right; white-space:nowrap;">
              <div style="font-size:13px; font-weight:700;">{formatRp(r.ringkasan.total_rincian)}</div>
              <div style="font-size:11px; color:var(--text-3);">
                {#if sebelum}{formatSelisih(r.ringkasan.total_rincian - sebelum.ringkasan.total_rincian)}{:else}rekam pertama{/if}
              </div>
            </div>
            {#if r.uji_coba_id === null}
              <button onclick={() => formTag = { rekam: r }} class="btn btn-ghost" style="font-size:11px; align-self:center;">Beri tag</button>
            {/if}
          </div>
        {/each}
      </div>
      {#if rekamCabang.length > 8}
        <button onclick={() => tampilSemuaRekam = !tampilSemuaRekam} class="btn btn-ghost" style="font-size:11px; margin-top:8px;">
          {tampilSemuaRekam ? "Tampilkan lebih sedikit" : `Tampilkan semua (${rekamCabang.length})`}
        </button>
      {/if}
    {/if}
  </div>

  <!-- Navigasi ke rincian -->
  <div style="display:flex; gap:10px;">
    <a href="/anggaran/sub" class="btn btn-primary">📋 Susun Rincian Belanja →</a>
    <a href="/anggaran/uji-coba" class="btn btn-ghost">Rekam & Uji Coba</a>
    <a href="/anggaran/bandingkan" class="btn btn-ghost">⇄ Bandingkan</a>
    <a href="/anggaran/petakan" class="btn btn-ghost">⇢ Petakan SHS Rencana → Resmi</a>
  </div>

  {#if formTag?.ubah && adalahPergeseran(formTag.ubah)}
    <CatatPergeseran
      anggaranId={anggaran.id} ubah={formTag.ubah}
      onclose={() => formTag = null}
      onselesai={() => { formTag = null; muat().catch(e => toast.error(String(e))); }}
    />
  {:else if formTag}
    <BeriTag
      anggaranId={anggaran.id} {penetapan} {suratEdaran} rekam={formTag.rekam} ubah={formTag.ubah}
      onclose={() => formTag = null}
      onselesai={() => { formTag = null; muat().catch(e => toast.error(String(e))); }}
    />
  {/if}
{/if}
