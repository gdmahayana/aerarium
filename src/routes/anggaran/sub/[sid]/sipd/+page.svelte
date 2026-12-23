<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import { barisInduk, type Jenjang } from "$lib/rekening";
  import type { KodeShs as Kode } from "$lib/shs";
  import KodeShs from "$lib/components/KodeShs.svelte";

  interface RincianItem {
    id: number;
    uraian: string;
    spesifikasi: string | null;
    volume: number;
    satuan: string;
    koef2: number | null; satuan2: string | null;
    koef3: number | null; satuan3: string | null;
    koef4: number | null; satuan4: string | null;
    harga: number;
    ppn: number;
    shs_id: number | null;
    realisasi: number;
    dikunci: boolean;
  }
  interface RincianKeterangan { id: number; label: string; items: RincianItem[]; }
  interface RincianPengelompokan { id: number; label: string; jenis: string; keteranganList: RincianKeterangan[]; }
  interface RincianRekening { id: number; rekening_kode: string | null; rekening_uraian: string | null; jenjang: Jenjang[]; pengelompokanList: RincianPengelompokan[]; }

  const sid = $derived(Number($page.params.sid));

  let rekeningList = $state<RincianRekening[]>([]);
  let kodeShs = $state<Record<number, Kode>>({});
  let loading = $state(true);

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0 }).format(n);
  }

  function totalItemCalc(item: RincianItem) {
    const v = item.volume * (item.koef2 || 1) * (item.koef3 || 1) * (item.koef4 || 1);
    return v * item.harga * (item.ppn > 0 ? 1.11 : 1);
  }

  function koefString(item: RincianItem) {
    let parts = [item.volume + " " + item.satuan];
    if (item.koef2 && item.satuan2) parts.push(item.koef2 + " " + item.satuan2);
    if (item.koef3 && item.satuan3) parts.push(item.koef3 + " " + item.satuan3);
    if (item.koef4 && item.satuan4) parts.push(item.koef4 + " " + item.satuan4);
    return parts.join(" × ");
  }

  onMount(async () => {
    try {
      const rekList = await invoke<any[]>("get_rincian_rekening", { anggaranSubKegiatanId: sid });
      const result: RincianRekening[] = [];
      for (const rek of rekList) {
        const pgList = await invoke<any[]>("get_rincian_pengelompokan", { rincianRekeningId: rek.id });
        const pengelompokanList: RincianPengelompokan[] = [];
        for (const pg of pgList) {
          const ketList = await invoke<any[]>("get_rincian_keterangan", { rincianPengelompokanId: pg.id });
          const keteranganList: RincianKeterangan[] = [];
          for (const ket of ketList) {
            const items = await invoke<RincianItem[]>("get_rincian_item", { rincianKeteranganId: ket.id });
            keteranganList.push({ ...ket, items });
          }
          pengelompokanList.push({ ...pg, keteranganList });
        }
        result.push({ ...rek, pengelompokanList });
      }
      const ids = result.flatMap(r => r.pengelompokanList.flatMap(p => p.keteranganList.flatMap(k => k.items.flatMap(i => i.shs_id ?? []))));
      kodeShs = await invoke<Record<number, Kode>>("get_kode_shs", { ids });
      rekeningList = result;
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });
</script>

<div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:24px;">
  <div style="display:flex; align-items:center; gap:12px;">
    <a href="/anggaran/sub/{sid}" class="btn btn-ghost" style="font-size:12px;">← Rincian Belanja</a>
    <h2 style="font-size:16px; font-weight:700; color:var(--text);">View SIPD</h2>
  </div>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if rekeningList.length === 0}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3);">Belum ada rincian belanja.</p>
  </div>
{:else}
  <div style="display:flex; flex-direction:column; gap:0; border:1px solid var(--border); border-radius:8px; overflow:hidden;">
    {#each rekeningList as rek}
      <div style="padding:8px 16px; background:#0ea5e908; border-bottom:1px solid var(--border);">
        <span style="font-size:11px; font-family:monospace; color:var(--text-3); margin-right:10px;">{rek.rekening_kode}</span>
        <span style="font-size:12px; font-weight:600; color:var(--text);">{rek.rekening_uraian}</span>
        <div style="font-size:11px; color:var(--text-2); margin-top:2px;">{barisInduk(rek.jenjang.slice(0, -1))}</div>
      </div>

      {#each rek.pengelompokanList as pg}
        <div style="padding:6px 16px 6px 32px; border-bottom:1px solid var(--border); background:rgba(255,255,255,0.01);">
          <span style="font-size:11px; color:var(--text-3); font-weight:600;"># {pg.label}</span>
        </div>

        {#each pg.keteranganList as ket}
          <div style="padding:5px 16px 5px 48px; border-bottom:1px solid var(--border); background:rgba(255,255,255,0.01);">
            <span style="font-size:11px; color:var(--text-3);">- {ket.label}</span>
          </div>

          {#each ket.items as item, idx}
            <div style="display:flex; align-items:flex-start; gap:12px; padding:10px 16px 10px 64px; border-bottom:1px solid var(--border); {idx % 2 === 0 ? '' : 'background:rgba(255,255,255,0.01);'}">
              <div style="min-width:20px; font-size:11px; color:var(--text-3); padding-top:2px;">{idx + 1}</div>
              <div style="flex:1;">
                <div style="font-size:13px; font-weight:500; color:var(--text);">{item.uraian}</div>
                {#if item.spesifikasi}
                  <div style="font-size:11px; color:var(--text-3); margin-top:1px;">{item.spesifikasi}</div>
                {/if}
                <div style="font-size:11px; color:var(--text-3); margin-top:3px; font-family:monospace;">
                  {koefString(item)} × {formatRp(item.harga)}{item.ppn > 0 ? " +PPN" : ""}
                </div>
                {#if item.shs_id !== null && kodeShs[item.shs_id]}
                  <KodeShs shs={kodeShs[item.shs_id]} />
                {:else}
                  <div style="font-size:11px; color:var(--text-3); margin-top:4px;">Tanpa SHS</div>
                {/if}
              </div>
              <div style="min-width:120px; text-align:right;">
                <div style="font-size:13px; font-weight:600; color:var(--text);">{formatRp(totalItemCalc(item))}</div>
              </div>
            </div>
          {/each}
        {/each}
      {/each}
    {/each}
  </div>
{/if}