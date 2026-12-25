<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, untrack } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";
  import type { Jenjang } from "$lib/rekening";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Simpul {
    kode: string;
    level: number;
    nama: string | null;
    jenis: "rekening" | "barang";
    jumlah_shs: number;
    nilai: number;
  }
  interface Shs {
    id: number;
    jenis: string;
    sumber: string;
    kode: string;
    uraian: string;
    spesifikasi: string | null;
    satuan: string;
    harga: number;
    kelompok: string | null;
    rekening: string[];
  }
  interface Rinci {
    jenis: "rekening" | "barang";
    jenjang: Jenjang[];
    terkait: { kode: string; nama: string | null; jumlah_shs: number }[];
    jumlah_shs: number;
    shs: Shs[];
    pemakai: { sub_id: number; kode: string; uraian: string; jumlah_item: number; nilai: number }[];
  }

  const BATAS_HASIL = 100;

  let tahun = $state<TahunAnggaran | null>(null);
  let pohon = $state.raw<Simpul[]>([]);
  let loading = $state(true);
  let terbuka = $state<Set<string>>(new Set());
  let kata = $state("");
  let hasilShs = $state<Shs[]>([]);
  let rinci = $state<Rinci | null>(null);
  let namaBaru = $state("");
  let menyimpan = $state(false);

  let kode = $derived($page.url.searchParams.get("kode") ?? "");
  let simpul = $derived(pohon.find(s => s.kode === kode));
  let mencari = $derived(kata.trim().length >= 2);

  onMount(async () => {
    try {
      tahun = (await invoke<TahunAnggaran[]>("get_tahun_anggaran")).find(t => t.aktif) ?? null;
      if (tahun) await muatPohon();
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  });

  /** Kode barang yang tersimpan sebagai data sendiri, menurut angka kodenya. Hanya ini yang bisa dihapus. */
  let barang = $state<Map<string, number>>(new Map());
  const angkaKode = (k: string) => k.split(".").map(Number).join(".");
  let idBarang = $derived(barang.get(angkaKode(kode)));
  let menambah = $state(false);
  let formBarang = $state({ kode: "", uraian: "" });

  async function tambahBarang() {
    const k = formBarang.kode.trim(), uraian = formBarang.uraian.trim();
    // Akun 4 sampai 6 adalah rekening, yang dikelola di Master Data
    if (!/^[123789](\.\d+)+$/.test(k)) {
      toast.error("Kode barang diawali angka seperti 1 atau 8 dan dipisah titik. Kode 4 sampai 6 adalah rekening, tambahkan di Master Data.");
      return;
    }
    menyimpan = true;
    try {
      await invoke("tambah_kode_barang", { kode: k, uraian });
      await muatPohon();
      formBarang = { kode: "", uraian: "" };
      menambah = false;
      kata = "";
      toast.success(`Kode barang ${k} tersimpan`);
      pilih(k);
    } catch (e) { toast.error(String(e)); }
    finally { menyimpan = false; }
  }

  async function hapusBarang() {
    const id = idBarang;
    if (id === undefined || !(await tanya(`Hapus nama kode barang ${kode}? Item SHS dan rincian yang memakainya tidak berubah.`))) return;
    try {
      await invoke("hapus_kode_barang", { id });
      await muatPohon();
      toast.success("Kode barang dihapus");
      goto("/kode");
    } catch (e) { toast.error(String(e)); }
  }

  async function muatPohon() {
    barang = new Map((await invoke<[number, string, string][]>("get_kode_barang")).map(([id, k]) => [angkaKode(k), id]));
    pohon = await invoke<Simpul[]>("get_pohon_kode", { tahunAnggaranId: tahun!.id });
  }

  // Kode terpilih berubah: muat rinciannya dan buka induknya di pohon
  $effect(() => {
    const dipilih = kode;
    if (!tahun || !dipilih) { rinci = null; return; }
    namaBaru = "";
    invoke<Rinci | null>("get_rinci_kode", { tahunAnggaranId: tahun.id, kode: dipilih })
      .then(r => { if (dipilih === kode) rinci = r; })
      .catch(e => toast.error(String(e)));
    const bagian = dipilih.split(".");
    // untrack: membuka simpul lain tidak perlu memuat ulang rincian
    terbuka = new Set([...untrack(() => terbuka), ...bagian.map((_, i) => bagian.slice(0, i + 1).join("."))]);
  });

  // Cari item SHS setelah berhenti mengetik
  $effect(() => {
    const k = kata.trim();
    if (!tahun || k.length < 2) { hasilShs = []; return; }
    const tahunAnggaranId = tahun.id;
    const jeda = setTimeout(async () => {
      try {
        const h = await invoke<Shs[]>("cari_shs_kode", { tahunAnggaranId, kata: k });
        if (k === kata.trim()) hasilShs = h;
      } catch (e) { toast.error(String(e)); }
    }, 250);
    return () => clearTimeout(jeda);
  });

  let hasilKode = $derived.by(() => {
    if (!mencari) return [];
    const kataCari = kata.toLowerCase().trim().split(/\s+/);
    return pohon.filter(s => {
      const teks = `${s.kode} ${s.nama ?? ""}`.toLowerCase();
      return kataCari.every(k => teks.includes(k));
    });
  });

  let punyaAnak = $derived(new Set(pohon.filter(s => s.level > 1).map(s => induk(s.kode))));
  let pohonTampil = $derived(pohon.filter(s => {
    for (let k = induk(s.kode); k; k = induk(k)) if (!terbuka.has(k)) return false;
    return true;
  }));

  function induk(k: string) {
    const i = k.lastIndexOf(".");
    return i < 0 ? "" : k.slice(0, i);
  }
  function toggle(k: string) {
    const s = new Set(terbuka);
    s.has(k) ? s.delete(k) : s.add(k);
    terbuka = s;
  }
  function pilih(k: string) {
    goto(`/kode?kode=${encodeURIComponent(k)}`, { keepFocus: true, noScroll: true });
  }

  async function simpanNama() {
    if (!simpul || !namaBaru.trim()) return;
    menyimpan = true;
    try {
      const perintah = simpul.jenis === "rekening" ? "cari_atau_buat_rekening" : "tambah_kode_barang";
      await invoke(perintah, { kode: simpul.kode, uraian: namaBaru.trim() });
      await muatPohon();
      rinci = await invoke<Rinci | null>("get_rinci_kode", { tahunAnggaranId: tahun!.id, kode });
      namaBaru = "";
    } catch (e) {
      toast.error(String(e));
    } finally {
      menyimpan = false;
    }
  }

  function rp(n: number) {
    return "Rp " + Math.round(n).toLocaleString("id-ID");
  }
</script>

{#snippet lencana(jenis: string)}
  <span class="lencana" class:rekening={jenis === "rekening"}>{jenis === "rekening" ? "rekening" : "barang"}</span>
{/snippet}

{#snippet tautan(k: string, nama: string | null | undefined, ekor: string)}
  <button class="tautan" onclick={() => pilih(k)}>
    <span class="kode">{k}</span>
    <span class="nama" class:pudar={!nama}>{nama ?? "(nama belum ada)"}</span>
    <span class="ekor">{ekor}</span>
  </button>
{/snippet}

{#snippet tabelShs(daftar: Shs[])}
  {#each daftar as s (s.id)}
    <div class="shs">
      <div style="display:flex; gap:12px; justify-content:space-between;">
        <div style="font-weight:600;">{s.uraian}</div>
        <div style="white-space:nowrap;">{rp(s.harga)} / {s.satuan}</div>
      </div>
      <div class="pudar">{s.jenis} {s.sumber}{s.spesifikasi ? ` · ${s.spesifikasi}` : ""}</div>
      <div style="display:flex; flex-wrap:wrap; gap:6px; margin-top:4px;">
        {#if s.kelompok}<button class="cip" onclick={() => pilih(s.kelompok!)}>{s.kelompok}</button>{/if}
        {#each s.rekening as r}<button class="cip" onclick={() => pilih(r)}>{r}</button>{/each}
      </div>
    </div>
  {/each}
{/snippet}

<div class="page-header">
  <h2>Rujukan Kode</h2>
  <p>Rekening, kode barang, dan SHS dalam satu susunan kode. Pilih satu kode untuk melihat semua yang terhubung.</p>
</div>

{#if loading}
  <p class="pudar">Memuat...</p>
{:else if !tahun}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  <div style="display:flex; justify-content:space-between; gap:12px; margin-bottom:16px;">
    <input class="input" style="max-width:520px;" bind:value={kata}
      placeholder="Cari kode, nama rekening, kelompok barang, atau item SHS..." aria-label="Cari kode" />
    <button class="btn btn-ghost" aria-expanded={menambah} onclick={() => menambah = !menambah}>+ Kode barang</button>
  </div>
  {#if menambah}
    <form class="card tambah" onsubmit={(e) => { e.preventDefault(); tambahBarang(); }}>
      <label style="flex:0 0 200px;">Kode<input class="input" bind:value={formBarang.kode} placeholder="1.1.xx.xx.xx.xxxx" /></label>
      <label style="flex:1;">Nama kelompok barang<input class="input" bind:value={formBarang.uraian} /></label>
      <button class="btn btn-primary" disabled={menyimpan || !formBarang.kode.trim() || !formBarang.uraian.trim()}>Simpan</button>
      <button type="button" class="btn btn-ghost" onclick={() => menambah = false}>Batal</button>
      <span class="pudar" style="flex-basis:100%;">Biasanya terisi sendiri saat SHS resmi diimpor.</span>
    </form>
  {/if}

  <div class="dua-kolom">
    <div class="card panel">
      {#if mencari}
        <div class="judul">Kode ({hasilKode.length})</div>
        {#each hasilKode.slice(0, BATAS_HASIL) as s (s.kode)}
          {@render tautan(s.kode, s.nama, s.jumlah_shs ? `${s.jumlah_shs} SHS` : "")}
        {:else}
          <p class="kosong">Tidak ada kode yang cocok.</p>
        {/each}
        {#if hasilKode.length > BATAS_HASIL}<p class="kosong">Hanya {BATAS_HASIL} pertama yang tampil. Persempit pencarian.</p>{/if}
        <div class="judul">Item SHS ({hasilShs.length}{hasilShs.length === BATAS_HASIL ? " pertama" : ""})</div>
        {@render tabelShs(hasilShs)}
        {#if hasilShs.length === 0}<p class="kosong">Tidak ada item SHS yang cocok.</p>{/if}
      {:else}
        {#each pohonTampil as s (s.kode)}
          <div class="simpul" class:dipilih={s.kode === kode} style="padding-left:{(s.level - 1) * 16 + 8}px;">
            {#if punyaAnak.has(s.kode)}
              <button class="panah" onclick={() => toggle(s.kode)} aria-label={terbuka.has(s.kode) ? "Tutup" : "Buka"}>{terbuka.has(s.kode) ? "▾" : "▸"}</button>
            {:else}
              <span class="panah"></span>
            {/if}
            {@render tautan(s.kode, s.nama, s.jumlah_shs ? `${s.jumlah_shs} SHS` : "")}
          </div>
        {/each}
      {/if}
    </div>

    <div class="card panel">
      {#if !kode}
        <p class="kosong">Pilih kode di sebelah kiri.</p>
      {:else if rinci}
        <div style="padding:14px 16px; border-bottom:1px solid var(--border);">
          <div style="display:flex; gap:8px; align-items:center;">
            <span class="kode" style="font-size:13px;">{kode}</span>
            {@render lencana(rinci.jenis)}
            {#if idBarang !== undefined}<button class="btn btn-ghost" style="margin-left:auto; font-size:11px; padding:4px 10px;" onclick={hapusBarang}>Hapus</button>{/if}
          </div>
          <div style="font-size:16px; font-weight:700; margin-top:4px;">{rinci.jenjang.at(-1)?.uraian ?? "(nama belum ada)"}</div>
          {#if simpul && !rinci.jenjang.at(-1)?.uraian}
            <form style="display:flex; gap:8px; margin-top:8px;" onsubmit={(e) => { e.preventDefault(); simpanNama(); }}>
              <input class="input" bind:value={namaBaru} placeholder="Isi nama resminya" aria-label="Nama kode" />
              <button class="btn btn-primary" disabled={menyimpan || !namaBaru.trim()}>Simpan</button>
            </form>
          {/if}
          {#if simpul?.jenis === "rekening"}
            <div class="pudar" style="margin-top:4px;">Dianggarkan {rp(simpul.nilai)} di tahun {tahun.tahun}</div>
          {/if}
        </div>

        {#if rinci.jenjang.length > 1}
          <div class="judul">Susunan kode</div>
          {#each rinci.jenjang.slice(0, -1) as j (j.kode)}
            {@render tautan(j.kode, j.uraian, rinci.jenis === "rekening" ? j.tingkat : "")}
          {/each}
        {/if}

        <div class="judul">{rinci.jenis === "rekening" ? "Kelompok barang" : "Rekening"} terkait menurut SHS ({rinci.terkait.length})</div>
        {#each rinci.terkait as t (t.kode)}
          {@render tautan(t.kode, t.nama, `${t.jumlah_shs} SHS`)}
        {:else}
          <p class="kosong">Belum ada item SHS yang menghubungkan kode ini.</p>
        {/each}

        <div class="judul">Dipakai di anggaran {tahun.tahun} ({rinci.pemakai.length} sub kegiatan)</div>
        {#each rinci.pemakai as p (p.sub_id)}
          <a class="tautan" href="/anggaran/sub/{p.sub_id}">
            <span class="kode">{p.kode}</span>
            <span class="nama">{p.uraian}</span>
            <span class="ekor">{p.jumlah_item} item, {rp(p.nilai)}</span>
          </a>
        {:else}
          <p class="kosong">{rinci.jenis === "barang" ? "Belum ada item anggaran yang tertaut ke SHS di kode ini." : "Belum dipakai."}</p>
        {/each}

        <div class="judul">Item SHS ({rinci.jumlah_shs})</div>
        {@render tabelShs(rinci.shs)}
        {#if rinci.jumlah_shs > rinci.shs.length}<p class="kosong">Hanya {rinci.shs.length} pertama yang tampil.</p>{/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .dua-kolom { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 16px; align-items: start; }
  .panel { padding: 0; overflow: auto; max-height: calc(100vh - 230px); font-size: 12px; }
  .judul { padding: 8px 16px; background: var(--surface-2); font-size: 11px; font-weight: 700; color: var(--text-2); border-bottom: 1px solid var(--border); }
  .simpul { display: flex; align-items: flex-start; border-bottom: 1px solid var(--border); }
  .simpul .tautan { border-bottom: none; padding-left: 4px; }
  .dipilih { background: var(--surface-2); box-shadow: inset 3px 0 0 var(--accent); }
  .panah { width: 18px; flex-shrink: 0; padding: 7px 0; background: none; border: none; color: var(--text-2); cursor: pointer; font-size: 11px; line-height: 18px; }
  .tautan { display: flex; gap: 10px; align-items: baseline; width: 100%; padding: 7px 16px; background: none; border: none; border-bottom: 1px solid var(--border); text-align: left; font: inherit; color: var(--text); cursor: pointer; }
  .tautan:hover, .cip:hover { color: var(--accent); }
  .kode { font-family: monospace; font-size: 11px; font-weight: 600; color: var(--text-2); white-space: nowrap; }
  .nama { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .ekor { color: var(--text-2); white-space: nowrap; font-size: 11px; }
  .tambah { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 10px; margin-bottom: 16px; padding: 16px; }
  .tambah label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-2); }
  .pudar { color: var(--text-2); font-size: 11px; }
  .kosong { padding: 10px 16px; color: var(--text-2); }
  .shs { padding: 8px 16px; border-bottom: 1px solid var(--border); }
  .cip { font-family: monospace; font-size: 10px; padding: 1px 6px; border: none; border-radius: 3px; background: var(--surface-2); color: var(--text-2); cursor: pointer; }
  .lencana { font-size: 10px; font-weight: 700; padding: 1px 7px; border-radius: 3px; color: #fff; background: #6b21a8; }
  .lencana.rekening { background: #1d4ed8; }
</style>
