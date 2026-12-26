<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import Modal from "$lib/components/Modal.svelte";
  import { formatRp } from "$lib/format";
  import { toast } from "$lib/stores/toast";

  interface Selisih {
    item_id: number; anggaran_sub_kegiatan_id: number;
    sub_kode: string; sub_uraian: string;
    uraian: string; spesifikasi: string | null;
    harga_item: number; harga_shs: number;
    total_item: number; total_shs: number; realisasi: number;
    shs_jenis: string; shs_sumber: string; shs_satuan: string;
    satuan_beda: boolean;
  }

  let { anggaranId, onterapkan }: { anggaranId: number; onterapkan?: () => void } = $props();

  let daftar = $state<Selisih[]>([]);
  let dipilih = $state<Record<number, boolean>>({});
  let terbuka = $state(false);
  let menyimpan = $state(false);

  $effect(() => { muat(anggaranId); });

  /** Hitung ulang, misalnya setelah SHS diimpor. */
  export async function muat(id = anggaranId) {
    try {
      daftar = await invoke<Selisih[]>("get_selisih_harga_shs", { anggaranId: id });
      // Yang perlu dilihat dulu tidak ikut tercentang
      dipilih = Object.fromEntries(daftar.map((d) => [d.item_id, !perluDilihat(d)]));
    } catch (e) { toast.error(String(e)); }
  }

  function perluDilihat(d: Selisih) {
    return d.satuan_beda || d.total_shs < d.realisasi;
  }

  let diAtas = $derived(daftar.filter((d) => d.harga_item > d.harga_shs).length);
  let terpilih = $derived(daftar.filter((d) => dipilih[d.item_id]));
  let perubahan = $derived(terpilih.reduce((s, d) => s + d.total_shs - d.total_item, 0));
  let perSub = $derived.by(() => {
    const grup = new Map<number, Selisih[]>();
    for (const d of daftar) grup.set(d.anggaran_sub_kegiatan_id, [...(grup.get(d.anggaran_sub_kegiatan_id) ?? []), d]);
    return [...grup.values()];
  });

  function tandai(n: number) {
    return (n > 0 ? "+" : n < 0 ? "−" : "") + formatRp(Math.abs(n));
  }

  function pilihSemua(ya: boolean) {
    dipilih = Object.fromEntries(daftar.map((d) => [d.item_id, ya]));
  }

  async function terapkan() {
    menyimpan = true;
    try {
      const n = await invoke<number>("terapkan_harga_shs", { anggaranId, itemIds: terpilih.map((d) => d.item_id) });
      await muat();
      if (daftar.length === 0) terbuka = false;
      onterapkan?.();
      toast.success(`Harga ${n} item disamakan dengan SHS. Harga sebelumnya tersimpan di Riwayat Rekam.`, 8000);
    } catch (e) { toast.error(String(e)); }
    finally { menyimpan = false; }
  }
</script>

{#if daftar.length > 0}
  <p style="margin-bottom:12px; font-size:13px; color:var(--text-2);">
    <span style="color:var(--warning);">{daftar.length} item</span> harganya berbeda dengan SHS.
    <button style="border:none; background:none; color:var(--accent); font:inherit; font-weight:600; cursor:pointer;" onclick={() => terbuka = true}>Lihat selisih</button>
  </p>
{/if}

<Modal open={terbuka} judul="Selisih harga dengan SHS" lebar={920} onclose={() => terbuka = false}>
  <p style="font-size:12px; color:var(--text-2); margin-bottom:12px;">Harga belum berubah. Centang item yang harganya ingin disamakan dengan SHS.</p>
  <div style="display:flex; gap:8px; margin-bottom:8px;">
    <button class="btn btn-ghost" style="font-size:12px;" onclick={() => pilihSemua(true)}>Pilih semua</button>
    <button class="btn btn-ghost" style="font-size:12px;" onclick={() => pilihSemua(false)}>Kosongkan pilihan</button>
  </div>
  <div style="max-height:52vh; overflow:auto; border:1px solid var(--border); border-radius:6px;">
    <table>
      <thead>
        <tr><th></th><th>Item</th><th class="n">Harga item</th><th class="n">Harga SHS</th><th class="n">Perubahan total</th></tr>
      </thead>
      <tbody>
        {#each perSub as grup, i (grup[0].anggaran_sub_kegiatan_id)}
          <KepalaKegiatan kode={grup[0].sub_kode} sebelum={perSub[i - 1]?.[0].sub_kode} kolom={5} />
          <tr class="sub"><td colspan="5"><span style="font-family:monospace;">{grup[0].sub_kode}</span> {grup[0].sub_uraian}</td></tr>
          {#each grup as d (d.item_id)}
            <tr>
              <td><input type="checkbox" aria-label="Samakan harga {d.uraian}" bind:checked={dipilih[d.item_id]} /></td>
              <td>
                {d.uraian}
                {#if d.spesifikasi && d.spesifikasi !== "-"}<div class="ket">{d.spesifikasi}</div>{/if}
                {#if d.shs_sumber !== "resmi"}<div class="ket">Memakai SHS rencana</div>{/if}
                {#if d.satuan_beda}<div class="awas">Satuan SHS-nya {d.shs_satuan}, periksa dulu</div>{/if}
                {#if d.total_shs < d.realisasi}<div class="awas">Totalnya akan di bawah realisasi {formatRp(d.realisasi)}</div>{/if}
              </td>
              <td class="n">{formatRp(d.harga_item)}</td>
              <td class="n">{formatRp(d.harga_shs)}</td>
              <td class="n">{tandai(d.total_shs - d.total_item)}</td>
            </tr>
          {/each}
        {/each}
      </tbody>
    </table>
  </div>
  <div style="display:flex; align-items:center; gap:10px; margin-top:14px; flex-wrap:wrap;">
    <span style="flex:1; font-size:13px;">Total rincian berubah <strong>{tandai(perubahan)}</strong></span>
    <button class="btn btn-ghost" onclick={() => terbuka = false}>Tutup</button>
    <button class="btn btn-primary" disabled={menyimpan || terpilih.length === 0} onclick={terapkan}>
      {menyimpan ? "Menyimpan..." : `Samakan harga ${terpilih.length} item`}
    </button>
  </div>
</Modal>

<style>
  table { width: 100%; border-collapse: collapse; font-size: 12px; }
  th { position: sticky; top: 0; background: var(--surface); text-align: left; color: var(--text-2); font-weight: 600; }
  th, td { padding: 7px 10px; border-bottom: 1px solid var(--border); vertical-align: top; }
  .n { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .sub td { background: var(--surface-2); font-weight: 600; }
  .ket { font-size:12px; color: var(--text-2); }
  .awas { font-size:12px; color: var(--warning); }
</style>
