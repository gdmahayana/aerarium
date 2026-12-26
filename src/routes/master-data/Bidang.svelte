<script lang="ts">
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";

  interface Bidang { id: number; nama: string; penunjang: boolean; }
  interface Sub { kode: string; uraian: string; program: string; bidang_id: number | null; dianggarkan: boolean; }

  let { tahunId, tahun }: { tahunId: number; tahun: number } = $props();

  let bidang = $state<Bidang[]>([]);
  let sub = $state<Sub[]>([]);
  let memuat = $state(true);
  let baru = $state("");
  let ubah = $state<{ id: number; nama: string } | null>(null);
  /** id bidang, "tanpa" untuk yang belum punya, atau "semua" */
  let saringan = $state<number | "tanpa" | "semua">("semua");
  let hanyaTahunIni = $state(true);
  let cari = $state("");
  let dipilih = $state<string[]>([]);
  let tujuan = $state("");

  const adaTahunIni = $derived(sub.some(s => s.dianggarkan));
  const dasar = $derived(adaTahunIni && hanyaTahunIni ? sub.filter(s => s.dianggarkan) : sub);
  const tampil = $derived.by(() => {
    const kata = cari.trim().toLowerCase();
    return dasar.filter(s =>
      (saringan === "semua" || s.bidang_id === (saringan === "tanpa" ? null : saringan))
      && (!kata || `${s.kode} ${s.uraian} ${s.program}`.toLowerCase().includes(kata)));
  });
  // Yang tersembunyi oleh saringan tidak boleh ikut berubah
  const terpilih = $derived(tampil.filter(s => dipilih.includes(s.kode)).map(s => s.kode));
  const jumlah = (id: number | null) => dasar.filter(s => s.bidang_id === id).length;

  onMount(async () => {
    await jalankan(async () => {});
    memuat = false;
  });

  async function jalankan(kerja: () => Promise<unknown>): Promise<boolean> {
    try {
      await kerja();
      ({ bidang, sub } = await invoke<{ bidang: Bidang[]; sub: Sub[] }>("get_bidang", { tahunAnggaranId: tahunId || null }));
      return true;
    } catch (e) { toast.error(String(e)); return false; }
  }

  async function tambah(e: SubmitEvent) {
    e.preventDefault();
    if (await jalankan(() => invoke("simpan_bidang", { id: null, nama: baru }))) baru = "";
  }

  async function simpanNama(e: SubmitEvent) {
    e.preventDefault();
    if (await jalankan(() => invoke("simpan_bidang", { ...ubah }))) ubah = null;
  }

  async function hapus(b: Bidang) {
    const n = sub.filter(s => s.bidang_id === b.id).length;
    if (!(await tanya(n ? `${n} sub kegiatannya menjadi tanpa bidang. Realisasi yang sudah masuk tidak berubah.` : "Belum ada sub kegiatan yang memakainya.", { title: `Hapus bidang ${b.nama}?` }))) return;
    if (await jalankan(() => invoke("hapus_bidang", { id: b.id })) && saringan === b.id) saringan = "semua";
  }

  const pasang = (kodeSub: string[], id: string) => jalankan(() => invoke("pasang_bidang", { kodeSub, bidangId: id ? Number(id) : null }));

  async function pasangTerpilih() {
    if (await pasang(terpilih, tujuan)) dipilih = [];
  }

  function pilihSemua(ya: boolean) {
    dipilih = ya ? tampil.map(s => s.kode) : [];
  }
</script>

{#if memuat}
  <p class="info">Memuat...</p>
{:else}
  <div class="card tag">
    <p class="info">Tag bidang menentukan lembar Realisasi Fisik yang diterima tiap bidang. Satu bidang bisa memegang sub kegiatan dari program mana saja.</p>
    <ul>
      {#each bidang as b (b.id)}
        <li>
          {#if ubah?.id === b.id}
            <form onsubmit={simpanNama}>
              <!-- svelte-ignore a11y_autofocus -->
              <input class="input" aria-label="Nama bidang" bind:value={ubah.nama} autofocus onkeydown={e => { if (e.key === "Escape") ubah = null; }} />
              <button class="btn btn-primary">Simpan</button>
              <button type="button" class="btn btn-ghost" onclick={() => ubah = null}>Batal</button>
            </form>
          {:else}
            <span class="nama">{b.nama}{#if b.penunjang}<br /><span class="kecil">Otomatis untuk program penunjang yang belum diatur</span>{/if}</span>
            <span class="kecil">{jumlah(b.id)} sub kegiatan</span>
            <button class="btn btn-ghost" onclick={() => ubah = { id: b.id, nama: b.nama }}>Ubah</button>
            <button class="btn btn-ghost" onclick={() => hapus(b)}>Hapus</button>
          {/if}
        </li>
      {/each}
    </ul>
    <form onsubmit={tambah}>
      <input class="input" aria-label="Nama bidang baru" placeholder="Nama bidang baru" bind:value={baru} />
      <button class="btn btn-primary" disabled={!baru.trim()}>Tambah bidang</button>
    </form>
  </div>

  {#if !sub.length}
    <p class="info">Belum ada sub kegiatan. Tambahkan di tab Program & Kegiatan.</p>
  {:else}
    <div class="cara">
      {#each [["semua", `Semua (${dasar.length})`], ["tanpa", `Belum ada bidang (${jumlah(null)})`], ...bidang.map(b => [b.id, `${b.nama} (${jumlah(b.id)})`])] as [id, label] (id)}
        <button class="btn btn-ghost" class:dipilih={saringan === id} aria-pressed={saringan === id} onclick={() => saringan = id as typeof saringan}>{label}</button>
      {/each}
      <input class="input cari" type="search" placeholder="Cari sub kegiatan atau program" aria-label="Cari sub kegiatan atau program" bind:value={cari} />
    </div>
    <div class="cara">
      {#if adaTahunIni}<label class="info"><input type="checkbox" bind:checked={hanyaTahunIni} /> Hanya yang dianggarkan {tahun}</label>{/if}
      {#if terpilih.length}
        <span class="massal">
          <span class="info">{terpilih.length} dipilih, pasang ke</span>
          <select class="input" aria-label="Bidang untuk yang dipilih" bind:value={tujuan}><option value="">Tanpa bidang</option>{#each bidang as b}<option value={String(b.id)}>{b.nama}</option>{/each}</select>
          <button class="btn btn-primary" onclick={pasangTerpilih}>Pasang</button>
        </span>
      {/if}
    </div>
    <div class="card daftar">
      <table>
        <thead><tr>
          <th class="centang"><input type="checkbox" aria-label="Pilih semua yang tampil" checked={tampil.length > 0 && terpilih.length === tampil.length} onchange={e => pilihSemua(e.currentTarget.checked)} /></th>
          <th>Sub kegiatan</th><th class="bidang">Bidang</th>
        </tr></thead>
        <tbody>
          {#each tampil as s (s.kode)}
            <tr>
              <td class="centang"><input type="checkbox" aria-label="Pilih {s.uraian}" value={s.kode} bind:group={dipilih} /></td>
              <td><span class="kode">{s.kode}</span> {s.uraian}<JalurKegiatan kode={s.kode} /></td>
              <td><select class="input" aria-label="Bidang {s.uraian}" value={s.bidang_id === null ? "" : String(s.bidang_id)} onchange={e => pasang([s.kode], e.currentTarget.value)}><option value="">Belum ada</option>{#each bidang as b}<option value={String(b.id)}>{b.nama}</option>{/each}</select></td>
            </tr>
          {:else}
            <tr><td colspan="3" class="info">Tidak ada sub kegiatan yang cocok.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
{/if}

<style>
  .info { font-size: 13px; color: var(--text-2); }
  .tag { padding: 16px; margin-bottom: 20px; max-width: 760px; }
  .tag ul { list-style: none; padding: 0; margin: 12px 0; }
  .tag li { display: flex; align-items: center; gap: 10px; padding: 8px 0; border-bottom: 1px solid var(--border); font-size: 13px; }
  .tag .btn { font-size: 12px; }
  .nama { flex: 1; }
  form { display: flex; flex: 1; gap: 8px; }
  .cara { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-bottom: 10px; min-height: 34px; }
  .cari { width: 270px; margin-left: auto; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .massal { display: flex; align-items: center; gap: 8px; margin-left: auto; }
  .massal select { width: 220px; }
  .daftar { padding: 0; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: middle; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); }
  tbody tr:last-child td { border-bottom: none; }
  .centang { width: 40px; }
  .bidang { width: 260px; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .kecil { font-size: 12px; color: var(--text-2); }
</style>
