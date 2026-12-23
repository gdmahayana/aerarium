<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Modal from "$lib/components/Modal.svelte";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";
  import { jumlah, kemiripan, melebihi, penunjang, tulisPersen, type AncerAncer, type Belanja } from "$lib/ancer";

  interface Props {
    anggaranId: number;
    ancer: AncerAncer;
    semuaAncer: AncerAncer[];
    belanja: Belanja[];
    onclose: () => void;
    onselesai: () => void;
  }
  let { anggaranId, ancer, semuaAncer, belanja, onclose, onselesai }: Props = $props();

  // Dialog dibuat ulang tiap dibuka, jadi cukup membaca keadaan awalnya
  // svelte-ignore state_referenced_locally
  const awal = new Set(belanja.flatMap(b => b.item).filter(i => i.ancer_id === ancer.id).map(i => i.id));
  // svelte-ignore state_referenced_locally
  const adaPenunjang = belanja.some(b => penunjang(b.sub_kode));

  let dipilih = $state(new Set(awal));
  let dibuka = $state(new Set<number>());
  let cari = $state("");
  let semuaProgram = $state(!adaPenunjang);
  let sibuk = $state(false);

  const nama = $derived(new Map(semuaAncer.map(a => [a.id, a.uraian])));

  // Yang sudah ditandai di atas, lalu yang namanya mirip. Urutannya tetap selama dialog terbuka.
  // svelte-ignore state_referenced_locally
  const urut = belanja
    .map(b => ({ b, nilai: (b.item.some(i => awal.has(i.id)) ? 2 : 0) + kemiripan(ancer.uraian, b.rekening_uraian) }))
    .toSorted((x, y) => y.nilai - x.nilai)
    .map(x => x.b);

  let tampil = $derived.by(() => {
    const kata = cari.toLowerCase().split(/\s+/).filter(Boolean);
    return urut.filter(b => {
      if (!semuaProgram && !penunjang(b.sub_kode) && !b.item.some(i => awal.has(i.id))) return false;
      const teks = `${b.rekening_kode} ${b.rekening_uraian} ${b.sub_kode} ${b.sub_uraian} ${b.item.map(i => i.uraian).join(" ")}`.toLowerCase();
      return kata.every(k => teks.includes(k));
    });
  });
  let itemTampil = $derived(tampil.flatMap(b => b.item));
  let semuaDicentang = $derived(itemTampil.length > 0 && itemTampil.every(i => dipilih.has(i.id)));
  let total = $derived(jumlah(belanja.flatMap(b => b.item).filter(i => dipilih.has(i.id))));
  let lebih = $derived(melebihi(total, ancer.pagu));

  function centang(ids: number[], ya: boolean) {
    const s = new Set(dipilih);
    for (const id of ids) ya ? s.add(id) : s.delete(id);
    dipilih = s;
  }

  function buka(id: number) {
    const s = new Set(dibuka);
    s.has(id) ? s.delete(id) : s.add(id);
    dibuka = s;
  }

  /** Ancer-ancer lain yang sedang dipakai item ini, karena mencentangnya berarti memindahkan */
  const milikLain = (b: Belanja) =>
    [...new Set(b.item.flatMap(i => i.ancer_id !== null && i.ancer_id !== ancer.id ? nama.get(i.ancer_id) ?? [] : []))].join(", ");

  async function simpan() {
    sibuk = true;
    try {
      const tambah = [...dipilih].filter(id => !awal.has(id)), lepas = [...awal].filter(id => !dipilih.has(id));
      if (tambah.length) await invoke("tandai_ancer_ancer", { anggaranId, itemIds: tambah, ancerId: ancer.id });
      if (lepas.length) await invoke("tandai_ancer_ancer", { anggaranId, itemIds: lepas, ancerId: null });
      onselesai();
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }
</script>

<Modal open judul="Belanja yang memakai {ancer.uraian}" lebar={860} {onclose}>
  <div class="alat">
    <input class="input" type="search" aria-label="Cari belanja" bind:value={cari} placeholder="Cari rekening, sub kegiatan, atau item..." />
    {#if adaPenunjang}
      <label><input type="checkbox" bind:checked={semuaProgram} /> Semua program</label>
    {/if}
    <label>
      <input type="checkbox" checked={semuaDicentang} disabled={!itemTampil.length}
        onchange={(e) => centang(itemTampil.map(i => i.id), e.currentTarget.checked)} />
      Centang semua yang tampil
    </label>
  </div>

  <div class="daftar">
    {#each tampil as b (b.rincian_rekening_id)}
      {@const n = b.item.filter(i => dipilih.has(i.id)).length}
      {@const lain = milikLain(b)}
      <div class="baris">
        <input type="checkbox" aria-label="{b.rekening_uraian} di {b.sub_uraian}" checked={n === b.item.length} indeterminate={n > 0 && n < b.item.length}
          onchange={(e) => centang(b.item.map(i => i.id), e.currentTarget.checked)} />
        <div class="isi">
          <div>{b.rekening_uraian}</div>
          <div class="kecil">{b.sub_kode} {b.sub_uraian}</div>
          {#if lain}<div class="kecil pindah">Sekarang memakai {lain}</div>{/if}
        </div>
        {#if b.item.length > 1}
          <button class="btn btn-ghost" aria-expanded={dibuka.has(b.rincian_rekening_id)} onclick={() => buka(b.rincian_rekening_id)}>{b.item.length} item</button>
        {/if}
        <div class="nominal">{formatRp(jumlah(b.item))}</div>
      </div>
      {#if dibuka.has(b.rincian_rekening_id)}
        {#each b.item as i (i.id)}
          <label class="baris item">
            <input type="checkbox" checked={dipilih.has(i.id)} onchange={(e) => centang([i.id], e.currentTarget.checked)} />
            <span class="isi">{i.uraian || "(tanpa uraian)"}</span>
            <span class="nominal">{formatRp(i.jumlah)}</span>
          </label>
        {/each}
      {/if}
    {:else}
      <p class="kosong">Tidak ada belanja yang cocok.</p>
    {/each}
  </div>

  <div class="kaki">
    <div>
      <strong class:lebih>{formatRp(total)}</strong> dari {formatRp(ancer.pagu)}, terpakai {tulisPersen(total, ancer.pagu)}
    </div>
    <button class="btn btn-ghost" onclick={onclose}>Batal</button>
    <button class="btn btn-primary" disabled={sibuk} onclick={simpan}>Simpan</button>
  </div>
</Modal>

<style>
  .alat { display: flex; align-items: center; gap: 14px; margin-bottom: 10px; font-size: 12px; color: var(--text-2); }
  .alat .input { flex: 1; }
  .alat label { display: flex; align-items: center; gap: 6px; white-space: nowrap; cursor: pointer; }
  .daftar { height: 46vh; overflow-y: auto; border: 1px solid var(--border); border-radius: 6px; }
  .baris { display: flex; align-items: center; gap: 12px; padding: 9px 12px; border-bottom: 1px solid var(--border); font-size: 13px; }
  .baris .btn { font-size: 11px; padding: 3px 8px; }
  .item { padding-left: 38px; font-size: 12px; color: var(--text-2); cursor: pointer; background: var(--surface-2); }
  .isi { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .kecil { font-size: 11px; color: var(--text-2); }
  .pindah { color: var(--warning); }
  .nominal { min-width: 120px; text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .kosong { padding: 32px; text-align: center; font-size: 13px; color: var(--text-2); }
  .kaki { display: flex; align-items: center; gap: 8px; margin-top: 14px; font-size: 13px; color: var(--text-2); }
  .kaki div { flex: 1; }
  strong { color: var(--text); font-variant-numeric: tabular-nums; }
  .lebih { color: var(--warning); }
</style>
