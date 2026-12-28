<script lang="ts">
  import { formatRp } from "$lib/format";
  import { salin } from "$lib/salin";
  import { teksKode, type KodeTerbit } from "$lib/usulan";
  import Modal from "$lib/components/Modal.svelte";

  interface Props {
    kode: KodeTerbit[];
    tahun: number;
    /** Usulan yang bisa dipilih, dan yang sedang dibuka */
    usulan: { id: number; judul: string }[];
    dibuka: number;
    onclose: () => void;
  }
  let { kode, tahun, usulan, dibuka, onclose }: Props = $props();

  const TANPA = "\0tanpa";
  // Dibuat ulang setiap dialog dibuka, jadi cukup dibaca sekali
  // svelte-ignore state_referenced_locally
  let usulanId = $state(kode.some(k => k.usulan_id.includes(dibuka)) ? dibuka : 0);
  let bidang = $state("");
  let dilepas = $state<Record<number, boolean>>({});

  const seusulan = $derived(kode.filter(k => !usulanId || k.usulan_id.includes(usulanId)));
  const namaBidang = $derived([...new Set(seusulan.flatMap(k => k.bidang))].sort((a, b) => a.localeCompare(b, "id")));
  const adaTanpa = $derived(seusulan.some(k => k.bidang.length === 0));
  const tampil = $derived(seusulan.filter(k => !bidang || (bidang === TANPA ? k.bidang.length === 0 : k.bidang.includes(bidang))));
  const dipilih = $derived(tampil.filter(k => !dilepas[k.id]));
  const teks = $derived(teksKode(dipilih, tahun, bidang === TANPA ? "" : bidang));
</script>

<Modal open judul="Kirim kode SHS ke bidang" lebar={820} {onclose}>
  <div class="saring">
    <label><span>Usulan</span>
      <select class="input" bind:value={usulanId} onchange={() => bidang = ""}>
        <option value={0}>Semua usulan {tahun}</option>
        {#each usulan.filter(u => kode.some(k => k.usulan_id.includes(u.id))) as u (u.id)}<option value={u.id}>{u.judul}</option>{/each}
      </select>
    </label>
    <label><span>Bidang</span>
      <select class="input" bind:value={bidang}>
        <option value="">Semua bidang</option>
        {#each namaBidang as b (b)}<option value={b}>{b}</option>{/each}
        {#if adaTanpa}<option value={TANPA}>Belum diketahui bidangnya</option>{/if}
      </select>
    </label>
  </div>

  <div class="daftar">
    {#each tampil as k (k.id)}
      <label class="baris">
        <input type="checkbox" bind:checked={() => !dilepas[k.id], v => dilepas[k.id] = !v} />
        <span class="isi">
          {k.uraian}{#if k.spesifikasi && k.spesifikasi !== "-"}<span class="redup"> · {k.spesifikasi}</span>{/if}
          <span class="kecil redup"><span class="kode">{k.kode}</span> · {k.bidang.join(", ") || "belum diketahui bidangnya"}</span>
        </span>
        <span class="harga">
          {formatRp(k.harga)}<span class="kecil redup">/ {k.satuan}</span>
          {#if k.harga_usulan !== null}<span class="kecil kurang">diusulkan {formatRp(k.harga_usulan)}</span>{/if}
        </span>
      </label>
    {/each}
  </div>
  {#if adaTanpa}
    <p class="kecil redup" style="margin-top:8px;">Bidang dibaca dari sub kegiatan yang memakai item itu di rincian. Bidang tiap sub kegiatan diatur di <a href="/master-data" style="color:var(--accent);">Master Data</a>.</p>
  {/if}

  <label class="pesan"><span>Pesan yang disalin</span>
    <textarea class="input" readonly rows="9" value={teks}></textarea>
  </label>
  <div style="display:flex; gap:10px; margin-top:14px;">
    <button class="btn btn-primary" disabled={dipilih.length === 0} onclick={() => salin(teks, `${dipilih.length} kode`)}>Salin {dipilih.length || ""} kode</button>
    <button class="btn btn-ghost" onclick={onclose}>Tutup</button>
  </div>
</Modal>

<style>
  .redup { color: var(--text-2); }
  .kurang { color: var(--warning); }
  .kecil { font-size: 12px; }
  .kode { font-family: monospace; }
  .saring { display: flex; gap: 12px; margin-bottom: 12px; }
  .saring label { flex: 1; min-width: 0; }
  .saring label > span, .pesan > span { display: block; margin-bottom: 4px; font-size: 12px; color: var(--text-2); }
  .daftar { max-height: 30vh; overflow-y: auto; border: 1px solid var(--border); border-radius: 6px; }
  .baris { display: flex; gap: 12px; align-items: flex-start; padding: 9px 12px; font-size: 13px; border-bottom: 1px solid var(--border); cursor: pointer; }
  .baris:last-child { border-bottom: none; }
  .baris:hover { background: var(--surface-2); }
  .baris input { margin-top: 4px; }
  .isi { flex: 1; min-width: 0; }
  .isi > .kecil, .harga > .kecil { display: block; }
  .harga { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .pesan { display: block; margin-top: 14px; }
  .pesan textarea { display: block; resize: vertical; line-height: 1.5; }
</style>
