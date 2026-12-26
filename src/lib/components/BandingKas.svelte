<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { banding, keterangan, meleset, TOLERANSI, type BandingKas, type Hasil } from "$lib/banding";
  import { formatRp } from "$lib/format";
  import { namaBulan } from "$lib/kredit";
  import { toast } from "$lib/stores/toast";

  /** Rekening yang rencananya belum dibagi per bulan */
  let { anggaranId, kosong }: { anggaranId: number; kosong: number } = $props();

  let memuat = $state(true);
  let data = $state<BandingKas | null>(null);
  /** Bulan yang dirinci di bawah, dihitung dari 0 */
  let pilih = $state(0);
  let kumulatif = $state(false);
  let buka = $state<Record<string, boolean>>({});

  const semua = $derived(data?.sub.flatMap(s => s.rekening) ?? []);
  const adaRencana = $derived(semua.some(b => b.rencana.some(n => n !== 0)));
  const bulan = $derived(Array.from({ length: 12 }, (_, i) => ({
    i, ini: banding(semua, i, false), sampai: banding(semua, i, true),
    sub: data!.sub.filter(s => meleset(banding(s.rekening, i, false))).length,
  })));
  const terakhir = $derived((data?.laporan.at(-1) ?? 1) - 1);
  const yangMeleset = $derived(bulan.filter(b => meleset(b.ini)));
  // Yang paling jauh dari rencana di atas
  const rincian = $derived((data?.sub ?? [])
    .map(s => ({
      ...s, h: banding(s.rekening, pilih, kumulatif),
      rekening: s.rekening.map(b => ({ ...b, h: banding([b], pilih, kumulatif) })).filter(b => b.h.rencana || b.h.realisasi),
    }))
    .filter(s => s.rekening.length)
    .sort((a, b) => Math.abs(b.h.selisih) - Math.abs(a.h.selisih)));

  onMount(async () => {
    try {
      data = await invoke<BandingKas>("get_banding_kas", { anggaranId });
      pilih = terakhir;
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });
</script>

{#snippet sel(h: Hasil)}
  <td class="kanan">{formatRp(h.rencana)}</td>
  <td class="kanan">{h.realisasi === null ? "-" : formatRp(h.realisasi)}</td>
  <td class="kanan" class:lebih={h.status === "lebih"} class:kurang={h.status === "kurang"}>{h.realisasi === null ? "-" : formatRp(h.selisih)}</td>
{/snippet}

{#if memuat}
  <p class="info">Memuat...</p>
{:else if !data}
  <p class="info">Perbandingan tidak bisa dimuat.</p>
{:else if !adaRencana}
  <div class="card tengah"><p class="info">Anggaran kas belum dibagi per bulan, jadi belum ada rencana yang bisa dibandingkan. Mulai dari tombol di atas.</p></div>
{:else if !data.laporan.length}
  <div class="card tengah">
    <p class="info">Rencana per bulan sudah ada. Unggah LPJ bulanan dari SIPD supaya terlihat bulan mana yang meleset.</p>
    <a class="btn btn-primary" href="/anggaran/keuangan">Buka Realisasi Keuangan</a>
  </div>
{:else}
  <p class="info ringkas">
    {#if yangMeleset.length}Meleset lebih dari {TOLERANSI * 100}% dari rencana: <b>{yangMeleset.map(b => namaBulan(b.i + 1)).join(", ")}</b>.
    {:else}Belum ada bulan yang meleset lebih dari {TOLERANSI * 100}% dari rencana.{/if}
    {#if kosong}{kosong} rekening belum dibagi per bulan, jadi realisasinya terhitung tidak direncanakan.{/if}
  </p>
  <div class="card gulir">
    <table>
      <thead>
        <tr><th rowspan="2">Bulan</th><th colspan="3" class="grup">Bulan itu saja</th><th rowspan="2">Keterangan</th><th colspan="3" class="grup">Sejak Januari</th></tr>
        <tr>{#each [0, 1] as _}<th class="kanan">Rencana</th><th class="kanan">Realisasi</th><th class="kanan">Selisih</th>{/each}</tr>
      </thead>
      <tbody>
        {#each bulan as b (b.i)}
          <tr class:dipilih={pilih === b.i}>
            <td>{#if b.ini.status || b.sampai.status}<button class="tautan" aria-pressed={pilih === b.i} onclick={() => { pilih = b.i; kumulatif = !b.ini.status; buka = {}; }}>{namaBulan(b.i + 1)}</button>{:else}{namaBulan(b.i + 1)}{/if}</td>
            {@render sel(b.ini)}
            <td class="kecil">
              <span class:lebih={b.ini.status === "lebih"} class:kurang={b.ini.status === "kurang"}>{keterangan(b.ini)}</span>
              {#if b.sub}<br />{b.sub} sub kegiatan meleset{/if}
            </td>
            {@render sel(b.sampai)}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <div class="alat">
    <h3>Rincian {namaBulan(pilih + 1)}</h3>
    <button class="btn btn-ghost" class:aktif={!kumulatif} aria-pressed={!kumulatif} disabled={!bulan[pilih].ini.status} onclick={() => kumulatif = false}>Bulan itu saja</button>
    <button class="btn btn-ghost" class:aktif={kumulatif} aria-pressed={kumulatif} disabled={!bulan[pilih].sampai.status} onclick={() => kumulatif = true}>Sejak Januari</button>
    <span class="info">Yang paling jauh dari rencana di atas.</span>
  </div>
  {#if !rincian.length}
    <div class="card tengah"><p class="info">Tidak ada rencana maupun realisasi di bulan ini.</p></div>
  {:else}
    <div class="card gulir">
      <table>
        <thead><tr><th>Sub kegiatan</th><th class="kanan">Rencana</th><th class="kanan">Realisasi</th><th class="kanan">Selisih</th><th>Keterangan</th></tr></thead>
        {#each rincian as s, i (s.kode)}
          <tbody>
            <KepalaKegiatan kode={s.kode} sebelum={rincian[i - 1]?.kode} kolom={5} />
            <tr>
              <td>
                <button class="lipat" aria-expanded={!!buka[s.kode]} onclick={() => buka[s.kode] = !buka[s.kode]}>
                  <span class="panah" aria-hidden="true">{buka[s.kode] ? "▾" : "▸"}</span>
                  <span><span class="kode">{s.kode}</span><br />{s.uraian}</span>
                </button>
              </td>
              {@render sel(s.h)}
              <td class="kecil" class:lebih={s.h.status === "lebih"} class:kurang={s.h.status === "kurang"}>{keterangan(s.h)}</td>
            </tr>
            {#if buka[s.kode]}
              {#each s.rekening as b (b.kode)}
                <tr class="anak">
                  <td><span class="kode">{b.kode}</span><br />{b.uraian}</td>
                  {@render sel(b.h)}
                  <td class="kecil" class:lebih={b.h.status === "lebih"} class:kurang={b.h.status === "kurang"}>{keterangan(b.h)}</td>
                </tr>
              {/each}
            {/if}
          </tbody>
        {/each}
      </table>
    </div>
  {/if}
{/if}

<style>
  .info { font-size: 13px; color: var(--text-2); }
  .ringkas { margin-bottom: 12px; }
  .ringkas b { color: var(--text); }
  .tengah { padding: 40px; text-align: center; }
  .tengah .info { max-width: 560px; margin: 0 auto; }
  .tengah .btn { margin-top: 12px; }
  .alat { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 20px 0 12px; }
  .alat h3 { font-size: 15px; margin-right: 8px; }
  .alat .info { margin-left: 6px; }
  .aktif { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .gulir { padding: 0; overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 7px 12px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; font-weight: 600; color: var(--text-2); background: var(--surface-2); }
  .grup { text-align: center; }
  tbody:last-child tr:last-child td { border-bottom: none; }
  .dipilih td { background: var(--surface-2); }
  .dipilih .tautan { font-weight: 600; }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .kecil { font-size: 12px; color: var(--text-2); }
  td.kecil { min-width: 170px; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .lebih { color: var(--danger); }
  .kurang { color: var(--warning); }
  .tautan { padding: 0; border: none; background: none; color: var(--accent); font: inherit; cursor: pointer; }
  .tautan:hover { text-decoration: underline; }
  .lipat { display: flex; gap: 8px; padding: 0; border: none; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .panah { flex-shrink: 0; width: 12px; color: var(--text-2); }
  .anak td:first-child { padding-left: 32px; }
</style>
