<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { onMount } from "svelte";
  import { salin } from "$lib/salin";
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
  interface RincianPengelompokan { id: number; label: string; jenis: string; sumber_dana_nama: string | null; keteranganList: RincianKeterangan[]; }
  interface RincianRekening { id: number; rekening_kode: string | null; rekening_uraian: string | null; jenjang: Jenjang[]; pengelompokanList: RincianPengelompokan[]; }

  const sid = $derived(Number($page.params.sid));

  let rekeningList = $state<RincianRekening[]>([]);
  let kodeShs = $state<Record<number, Kode>>({});
  let loading = $state(true);
  let sub = $state<{ kode: string; uraian: string } | null>(null);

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

  const totalRekening = (rek: RincianRekening) =>
    rek.pengelompokanList.reduce((s, p) => s + p.keteranganList.reduce((n, k) => n + k.items.reduce((m, i) => m + totalItemCalc(i), 0), 0), 0);

  async function muatNama() {
    const tahun = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
    if (!tahun) return;
    const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: tahun.id });
    const daftar = await invoke<{ anggaran_sub_kegiatan_id: number; kode: string; uraian: string }[]>("get_ringkasan_sub_kegiatan", { anggaranId: id });
    sub = daftar.find(r => r.anggaran_sub_kegiatan_id === sid) ?? null;
  }

  onMount(async () => {
    try {
      await muatNama();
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

<div class="page-header">
  <div><a href="/anggaran/sub/{sid}" style="font-size:12px; color:var(--text-2);">← Ubah rincian</a></div>
  {#if sub}<button class="salin" style="font-size:12px; margin-top:4px;" title="Klik untuk menyalin" onclick={() => salin(sub!.kode, `Kode ${sub!.kode}`)}>{sub.kode}</button>{/if}
  <h2>{sub?.uraian ?? "Rincian untuk SIPD"}</h2>
  <p>Susunannya sama dengan SIPD. Klik kode, uraian, atau harga satuan untuk menyalinnya.</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if rekeningList.length === 0}
  <div class="card" style="padding:48px; text-align:center;">
    <p style="font-size:13px; color:var(--text-3);">Belum ada rincian belanja.</p>
  </div>
{:else}
  <div class="total"><span>Total rincian</span><strong>{formatRp(rekeningList.reduce((s, r) => s + totalRekening(r), 0))}</strong></div>
  <div style="display:flex; flex-direction:column; gap:0; border:1px solid var(--border); border-radius:8px; overflow:hidden;">
    {#each rekeningList as rek}
      <div style="padding:8px 16px; background:var(--surface-2); border-bottom:1px solid var(--border);">
        <div style="display:flex; align-items:baseline; gap:10px;">
          <button class="salin" title="Klik untuk menyalin kode rekening" onclick={() => salin(rek.rekening_kode ?? "", `Kode ${rek.rekening_kode}`)}>{rek.rekening_kode}</button>
          <span style="flex:1; font-size:13px; font-weight:600; color:var(--text);">{rek.rekening_uraian}</span>
          <strong style="font-size:13px; font-variant-numeric:tabular-nums;">{formatRp(totalRekening(rek))}</strong>
        </div>
        <div style="font-size:11px; color:var(--text-2); margin-top:2px;">{barisInduk(rek.jenjang.slice(0, -1))}</div>
      </div>

      {#each rek.pengelompokanList as pg}
        <div style="padding:6px 16px 6px 32px; border-bottom:1px solid var(--border); background:rgba(255,255,255,0.01);">
          <span style="font-size:12px; color:var(--text-2); font-weight:600;">[#] {pg.label}</span>
          <div style="font-size:11px; color:var(--text-2); margin-top:2px;">{pg.jenis === "pemaketan" ? "Paket pekerjaan" : "Pengelompokan belanja"}, sumber dana: {pg.sumber_dana_nama ?? "belum diisi"}</div>
        </div>

        {#each pg.keteranganList as ket}
          <div style="padding:5px 16px 5px 48px; border-bottom:1px solid var(--border); background:rgba(255,255,255,0.01);">
            <span style="font-size:12px; color:var(--text-2);">[-] {ket.label}</span>
          </div>

          {#each ket.items as item, idx}
            <div style="display:flex; align-items:flex-start; gap:12px; padding:10px 16px 10px 64px; border-bottom:1px solid var(--border); {idx % 2 === 0 ? '' : 'background:rgba(255,255,255,0.01);'}">
              <div style="min-width:20px; font-size:11px; color:var(--text-3); padding-top:2px;">{idx + 1}</div>
              <div style="flex:1;">
                {#if item.uraian}<button class="salin teks" title="Klik untuk menyalin uraian" onclick={() => salin(item.uraian, "Uraian")}>{item.uraian}</button>{/if}
                {#if item.spesifikasi && item.spesifikasi !== "-"}
                  <div style="font-size:11px; color:var(--text-3); margin-top:1px;">{item.spesifikasi}</div>
                {/if}
                <div style="font-size:12px; color:var(--text-2); margin-top:3px;">
                  {koefString(item)} × <button class="salin" title="Klik untuk menyalin harga satuan" onclick={() => salin(String(item.harga).replace(".", ","), "Harga satuan")}>{formatRp(item.harga)}</button>{item.ppn > 0 ? " +PPN" : ""}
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

<style>
  .total { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 10px; font-size: 13px; color: var(--text-2); }
  .total strong { font-size: 16px; color: var(--text); font-variant-numeric: tabular-nums; }
  .salin {
    padding: 0 4px; margin-left: -4px; border: none; border-radius: 3px; background: none; color: inherit;
    font: inherit; text-align: left; cursor: copy; user-select: text;
  }
  .salin:hover { background: var(--surface-2); color: var(--accent); }
  .salin.teks { display: block; font-size: 13px; font-weight: 500; color: var(--text); }
</style>
