<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";

  interface Penetapan {
    id: number;
    anggaran_id: number;
    jenis: string;
    nomor: string | null;
    tanggal: string | null;
    created_at: string;
  }
  interface SubKegiatanDiff {
    master_sub_kegiatan_id: number;
    kode: string;
    uraian: string;
    pagu_a: number | null;
    pagu_b: number | null;
    total_rincian_a: number | null;
    total_rincian_b: number | null;
    selisih_pagu: number;
    selisih_rincian: number;
    status: string;
  }
  interface PerbandinganResult {
    penetapan_a: Penetapan;
    penetapan_b: Penetapan;
    sub_kegiatan: SubKegiatanDiff[];
    total_pagu_a: number;
    total_pagu_b: number;
    total_rincian_a: number;
    total_rincian_b: number;
  }

  let penetapanList = $state<Penetapan[]>([]);
  let idA = $state<number | null>(null);
  let idB = $state<number | null>(null);
  let hasil = $state<PerbandinganResult | null>(null);
  let loading = $state(false);
  let loadingList = $state(true);
  let filterStatus = $state("tambah,hapus,ubah");

  const warnaBadge: Record<string, string> = {
    tambah: "background:#065f46; color:#fff;",
    hapus:  "background:#9f1239; color:#fff;",
    ubah:   "background:#92400e; color:#fff;",
    sama:   "background:var(--surface-2); color:var(--text-3);",
  };
  const labelBadge: Record<string, string> = {
    tambah: "+ TAMBAH", hapus: "− HAPUS", ubah: "~ UBAH", sama: "= SAMA",
  };

  onMount(async () => {
    try {
      const list = await invoke<any[]>("get_tahun_anggaran");
      const aktif = list.find((t: any) => t.aktif);
      if (!aktif) return;
      const ang = await invoke<any>("get_anggaran", { tahunAnggaranId: aktif.id });
      penetapanList = await invoke<Penetapan[]>("get_penetapan", { anggaranId: ang.id });
    } catch(e) { toast.error(String(e)); }
    finally { loadingList = false; }
  });

  async function bandingkan() {
    if (!idA || !idB || idA === idB) { toast.error("Pilih dua penetapan yang berbeda"); return; }
    loading = true; hasil = null;
    try {
      hasil = await invoke<PerbandinganResult>("bandingkan_penetapan", { idA, idB });
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  }

  function formatRp(n: number | null) {
    if (n === null) return "—";
    return new Intl.NumberFormat("id-ID", { style:"currency", currency:"IDR", minimumFractionDigits:0 }).format(n);
  }
  function formatSelisih(n: number) {
    return (n > 0 ? "+" : "") + new Intl.NumberFormat("id-ID", { style:"currency", currency:"IDR", minimumFractionDigits:0 }).format(n);
  }

  let filterList = $derived(filterStatus.split(",").filter(Boolean));
  let hasilFiltered = $derived(hasil ? hasil.sub_kegiatan.filter(s => filterList.includes(s.status)) : []);
  let labelPen = (p: Penetapan) => p.jenis + (p.nomor ? " — " + p.nomor : "") + " (" + p.created_at.slice(0,10) + ")";
</script>

<div class="page-header">
  <div><a href="/anggaran" style="font-size:12px; color:var(--text-3); text-decoration:none;">← Anggaran</a></div>
  <h2>Bandingkan Penetapan</h2>
  <p>Diff antar snapshot DPA / DPPA</p>
</div>

{#if loadingList}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if penetapanList.length < 2}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3); margin-bottom:12px;">Butuh minimal 2 penetapan untuk dibandingkan.</p>
    <a href="/anggaran" class="btn btn-primary">Buat Penetapan →</a>
  </div>
{:else}
  <div class="card" style="padding:16px; margin-bottom:20px;">
    <div style="display:flex; gap:12px; align-items:flex-end; flex-wrap:wrap;">
      <div style="flex:1; min-width:200px;">
        <div class="label" style="margin-bottom:4px;">Penetapan A</div>
        <select class="input" bind:value={idA}>
          <option value={null}>Pilih...</option>
          {#each penetapanList as p}
            <option value={p.id}>{labelPen(p)}</option>
          {/each}
        </select>
      </div>
      <div style="font-size:16px; color:var(--text-3); padding-bottom:8px;">vs</div>
      <div style="flex:1; min-width:200px;">
        <div class="label" style="margin-bottom:4px;">Penetapan B</div>
        <select class="input" bind:value={idB}>
          <option value={null}>Pilih...</option>
          {#each penetapanList as p}
            <option value={p.id}>{labelPen(p)}</option>
          {/each}
        </select>
      </div>
      <button onclick={bandingkan} disabled={!idA || !idB || loading} class="btn btn-primary">
        {loading ? "Membandingkan..." : "Bandingkan →"}
      </button>
    </div>
  </div>

  {#if hasil}
    <div style="display:grid; grid-template-columns:repeat(4,1fr); gap:12px; margin-bottom:16px;">
      <div class="card" style="padding:12px;"><div style="font-size:11px; color:var(--text-3);">Pagu A</div><div style="font-size:14px; font-weight:700;">{formatRp(hasil.total_pagu_a)}</div></div>
      <div class="card" style="padding:12px;"><div style="font-size:11px; color:var(--text-3);">Pagu B</div><div style="font-size:14px; font-weight:700;">{formatRp(hasil.total_pagu_b)}</div></div>
      {@const sel = hasil.total_pagu_b - hasil.total_pagu_a}
      <div class="card" style="padding:12px;"><div style="font-size:11px; color:var(--text-3);">Selisih</div><div style="font-size:14px; font-weight:700; color:{sel>0?'#16a34a':sel<0?'#dc2626':'var(--text)'}">{formatSelisih(sel)}</div></div>
      <div class="card" style="padding:12px;"><div style="font-size:11px; color:var(--text-3);">Berubah</div><div style="font-size:14px; font-weight:700;">{hasil.sub_kegiatan.filter(s=>s.status!=='sama').length} / {hasil.sub_kegiatan.length}</div></div>
    </div>

    <div style="display:flex; gap:8px; margin-bottom:12px;">
      {#each ["tambah","hapus","ubah","sama"] as s}
        {@const aktif = filterList.includes(s)}
        <button onclick={() => { const l = filterList.includes(s) ? filterList.filter(x=>x!==s) : [...filterList,s]; filterStatus=l.join(","); }}
          style="font-size:11px; font-weight:600; padding:3px 10px; border-radius:4px; border:2px solid {aktif?'transparent':'var(--border)'}; cursor:pointer; {aktif?warnaBadge[s]:'background:transparent; color:var(--text-3);'}">
          {labelBadge[s]} ({hasil.sub_kegiatan.filter(x=>x.status===s).length})
        </button>
      {/each}
    </div>

    <div class="card" style="overflow:hidden;">
      <table style="width:100%; border-collapse:collapse;">
        <thead>
          <tr style="border-bottom:1px solid var(--border);">
            <th style="padding:8px 12px; text-align:left; font-size:11px; color:var(--text-3); text-transform:uppercase;"></th>
            <th style="padding:8px 12px; text-align:left; font-size:11px; color:var(--text-3); text-transform:uppercase;">Kode</th>
            <th style="padding:8px 12px; text-align:left; font-size:11px; color:var(--text-3); text-transform:uppercase;">Sub Kegiatan</th>
            <th style="padding:8px 12px; text-align:right; font-size:11px; color:var(--text-3); text-transform:uppercase;">Pagu A</th>
            <th style="padding:8px 12px; text-align:right; font-size:11px; color:var(--text-3); text-transform:uppercase;">Pagu B</th>
            <th style="padding:8px 12px; text-align:right; font-size:11px; color:var(--text-3); text-transform:uppercase;">Selisih</th>
          </tr>
        </thead>
        <tbody>
          {#each hasilFiltered as item, i}
            <tr style="border-bottom:1px solid var(--border); {i%2===1?'background:rgba(255,255,255,0.02);':''}">
              <td style="padding:8px 12px;"><span style="font-size:10px; font-weight:700; padding:2px 6px; border-radius:3px; {warnaBadge[item.status]}">{labelBadge[item.status]}</span></td>
              <td style="padding:8px 12px; font-family:monospace; font-size:11px; color:var(--text-3);">{item.kode}</td>
              <td style="padding:8px 12px; font-size:13px;">{item.uraian}</td>
              <td style="padding:8px 12px; text-align:right; font-size:12px; color:var(--text-2);">{formatRp(item.pagu_a)}</td>
              <td style="padding:8px 12px; text-align:right; font-size:12px; color:var(--text-2);">{formatRp(item.pagu_b)}</td>
              <td style="padding:8px 12px; text-align:right; font-size:12px; font-weight:600; color:{item.selisih_pagu>0?'#16a34a':item.selisih_pagu<0?'#dc2626':'var(--text-3)'}">{item.selisih_pagu!==0?formatSelisih(item.selisih_pagu):'—'}</td>
            </tr>
          {/each}
          {#if hasilFiltered.length === 0}
            <tr><td colspan="6" style="padding:32px; text-align:center; font-size:13px; color:var(--text-3);">Tidak ada item untuk filter ini</td></tr>
          {/if}
        </tbody>
      </table>
    </div>
  {/if}
{/if}
