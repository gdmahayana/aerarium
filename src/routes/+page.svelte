<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran { id: number; tahun_anggaran_id: number; tahap: string; catatan: string | null; }
  interface SuratEdaran { id: number; jenis: string; nomor: string; tanggal: string; }
  interface Penetapan { id: number; jenis: string; nomor: string | null; created_at: string; }

  const tahapConfig: Record<string, { label: string; warna: string }> = {
    bebas:     { label: "Bebas",     warna: "#6b7280" },
    ppas:      { label: "PPAS",      warna: "#2563eb" },
    rka:       { label: "RKA",       warna: "#7c3aed" },
    perubahan: { label: "Perubahan", warna: "#b45309" },
  };

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let anggaran = $state<Anggaran | null>(null);
  let suratEdaran = $state<SuratEdaran[]>([]);
  let penetapan = $state<Penetapan[]>([]);
  let summary = $state<[number, number, number] | null>(null);
  let loading = $state(true);

  onMount(async () => {
    try {
      const list = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = list.find(t => t.aktif) || null;
      if (tahunAktif) {
        [anggaran, summary] = await Promise.all([
          invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahunAktif.id }),
          invoke<[number, number, number]>("get_dashboard_summary", { tahunAnggaranId: tahunAktif.id }),
        ]);
        if (anggaran) {
          [suratEdaran, penetapan] = await Promise.all([
            invoke<SuratEdaran[]>("get_surat_edaran", { anggaranId: anggaran.id }),
            invoke<Penetapan[]>("get_penetapan", { anggaranId: anggaran.id }),
          ]);
        }
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  function formatRp(n: number) {
    if (n >= 1_000_000_000) return "Rp " + (n/1_000_000_000).toFixed(1) + " M";
    if (n >= 1_000_000)     return "Rp " + (n/1_000_000).toFixed(1) + " jt";
    return new Intl.NumberFormat("id-ID", { style:"currency", currency:"IDR", minimumFractionDigits:0 }).format(n);
  }
</script>

<div class="page-header">
  <h2>Dashboard</h2>
  <p>Aerarium — Budget Workspace OPD</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif}
  <div class="card" style="padding:48px; text-align:center; max-width:400px; margin:60px auto;">
    <p style="font-size:14px; font-weight:600; margin-bottom:8px;">Selamat datang di Aerarium</p>
    <p style="font-size:13px; color:var(--text-2); margin-bottom:20px;">Mulai dengan mengatur tahun anggaran aktif.</p>
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran →</a>
  </div>
{:else if anggaran}
  <!-- Summary -->
  <div style="display:grid; grid-template-columns:repeat(3,1fr); gap:12px; margin-bottom:24px;">
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px; text-transform:uppercase; letter-spacing:.05em;">Total Pagu</div>
      <div style="font-size:22px; font-weight:700;">{summary ? formatRp(summary[0]) : "—"}</div>
    </div>
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px; text-transform:uppercase; letter-spacing:.05em;">Total Rincian</div>
      <div style="font-size:22px; font-weight:700;">{summary ? formatRp(summary[1]) : "—"}</div>
      {#if summary && summary[0] > 0}
        {@const pct = (summary[1]/summary[0]*100).toFixed(1)}
        <div style="font-size:11px; color:var(--text-3); margin-top:4px;">{pct}% dari pagu</div>
      {/if}
    </div>
    <div class="card" style="padding:16px;">
      <div style="font-size:11px; color:var(--text-3); margin-bottom:6px; text-transform:uppercase; letter-spacing:.05em;">Sub Kegiatan</div>
      <div style="font-size:22px; font-weight:700;">{summary ? summary[2] : "—"}</div>
    </div>
  </div>

  <!-- Status anggaran -->
  <div style="display:grid; grid-template-columns:1fr 1fr; gap:12px; margin-bottom:24px;">
    <div class="card" style="padding:16px;">
      <div style="font-size:12px; font-weight:600; color:var(--text-2); margin-bottom:10px;">Status Anggaran {tahunAktif.tahun}</div>
      <div style="display:flex; align-items:center; gap:10px; margin-bottom:8px;">
        <span style="font-size:11px; font-weight:700; padding:3px 10px; border-radius:20px; background:{tahapConfig[anggaran.tahap]?.warna || '#6b7280'}; color:#fff;">{tahapConfig[anggaran.tahap]?.label || anggaran.tahap}</span>
        <span style="font-size:12px; color:var(--text-3);">Tahun {tahunAktif.tahun}</span>
      </div>
      {#if suratEdaran.length > 0}
        <div style="font-size:11px; color:var(--text-3);">
          {suratEdaran.length} Surat Edaran · {suratEdaran.filter(s => s.jenis === "normal").length} normal, {suratEdaran.filter(s => s.jenis === "perubahan").length} perubahan
        </div>
      {:else}
        <div style="font-size:11px; color:var(--text-3);">Belum ada Surat Edaran</div>
      {/if}
      <a href="/anggaran" class="btn btn-ghost" style="font-size:11px; margin-top:12px; display:inline-block;">Kelola Anggaran →</a>
    </div>

    <div class="card" style="padding:16px;">
      <div style="font-size:12px; font-weight:600; color:var(--text-2); margin-bottom:10px;">Penetapan</div>
      {#if penetapan.length === 0}
        <p style="font-size:12px; color:var(--text-3);">Belum ada penetapan (DPA/DPPA)</p>
      {:else}
        {#each penetapan as p}
          <div style="display:flex; align-items:center; gap:8px; margin-bottom:6px;">
            <span style="font-size:10px; font-weight:700; padding:2px 6px; border-radius:3px; background:{p.jenis === 'DPA' ? '#065f46' : '#6b21a8'}; color:#fff;">{p.jenis}</span>
            <span style="font-size:12px; color:var(--text-2);">{p.nomor || '(tanpa nomor)'}</span>
            <span style="font-size:11px; color:var(--text-3);">{p.created_at.slice(0,10)}</span>
          </div>
        {/each}
      {/if}
      <a href="/anggaran" class="btn btn-ghost" style="font-size:11px; margin-top:12px; display:inline-block;">Lihat Detail →</a>
    </div>
  </div>

  <!-- Quick actions -->
  <div style="display:flex; gap:10px; flex-wrap:wrap;">
    <a href="/anggaran/sub" class="btn btn-primary">📋 Susun Rincian →</a>
    <a href="/ssh" class="btn btn-ghost">🗄 Database SHS</a>
    <a href="/master-data" class="btn btn-ghost">⚙ Master Data</a>
  </div>
{/if}
