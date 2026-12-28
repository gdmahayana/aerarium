<script lang="ts">
  import { jalur, namaJalur } from "$lib/stores/jalur";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { tulisAngka } from "$lib/angka";
  import { formatRp } from "$lib/format";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import Modal from "$lib/components/Modal.svelte";

  type Persen = { pegawai: number; barang_jasa: number; modal: number; lain: number };
  interface Sub {
    id: number; master_id: number; kode: string; uraian: string; program_kode: string; program_uraian: string;
    pagu: number; hitungan: number; nilai: number | null;
  }
  interface Tempelan {
    baris: { master_id: number; kode: string; uraian: string; nilai: number }[];
    nol: number;
    tidak_dikenal: string[];
  }

  const JENIS: { kunci: keyof Persen; label: string }[] = [
    { kunci: "pegawai", label: "Belanja pegawai (%)" },
    { kunci: "barang_jasa", label: "Barang dan jasa (%)" },
    { kunci: "modal", label: "Belanja modal (%)" },
    { kunci: "lain", label: "Hibah dan lainnya (%)" },
  ];

  let memuat = $state(true);
  let tahun = $state(0);
  let anggaranId = $state<number | null>(null);
  let sub = $state<Sub[]>([]);
  let persen = $state<Record<keyof Persen, string>>({ pegawai: "", barang_jasa: "", modal: "", lain: "" });
  /** Isian angka sendiri per id master. Terpisah dari `sub` supaya ketikan tidak tertimpa saat hitungan dimuat ulang */
  let isian = $state<Record<number, string>>({});
  let menempel = $state(false);
  let teks = $state("");
  let hasil = $state<Tempelan | null>(null);
  let sibuk = $state(false);

  let persenTersimpan = "";

  onMount(async () => {
    try {
      const t = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      tahun = t.tahun;
      anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id })).id;
      await muat();
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muat() {
    const d = await invoke<{ persen: Persen; sub: Sub[] }>("get_prakiraan_maju", { anggaranId });
    sub = d.sub;
    isian = Object.fromEntries(d.sub.map(s => [s.master_id, s.nilai === null ? "" : String(s.nilai)]));
    for (const { kunci } of JENIS) persen[kunci] = d.persen[kunci] ? String(d.persen[kunci]) : "";
    persenTersimpan = JSON.stringify(persen);
  }

  async function simpanPersen() {
    const kini = JSON.stringify(persen);
    if (kini === persenTersimpan) return;
    try {
      await invoke("simpan_persen_prakiraan", {
        anggaranId, persen: Object.fromEntries(JENIS.map(({ kunci }) => [kunci, Number(persen[kunci]) || 0])),
      });
      persenTersimpan = kini;
      const d = await invoke<{ sub: Sub[] }>("get_prakiraan_maju", { anggaranId });
      for (const s of sub) s.hitungan = d.sub.find(x => x.id === s.id)?.hitungan ?? s.hitungan;
    } catch (e) { toast.error(String(e)); }
  }

  async function simpanNilai(s: Sub) {
    const teksIsian = isian[s.master_id];
    const nilai = teksIsian === "" ? null : Number(teksIsian);
    if (nilai === s.nilai) return;
    try {
      await invoke("simpan_nilai_prakiraan", { anggaranId, nilai: [[s.master_id, nilai]] });
      s.nilai = nilai;
    } catch (e) { toast.error(`Belum tersimpan: ${e}`); }
  }

  function kembalikan(s: Sub) {
    isian[s.master_id] = "";
    simpanNilai(s);
  }

  /** Enter menyimpan dengan cara yang sama seperti pindah isian */
  function enter(e: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (e.key === "Enter") e.currentTarget.blur();
  }

  const prakiraan = (s: Sub) => isian[s.master_id] === "" ? s.hitungan : Number(isian[s.master_id]);
  const jumlah = (daftar: Sub[], ambil: (s: Sub) => number) => daftar.reduce((n, s) => n + ambil(s), 0);

  function beda(maju: number, pagu: number) {
    if (Math.abs(maju - pagu) < 0.5) return "Tetap";
    if (pagu <= 0) return "Baru";
    const p = (maju / pagu - 1) * 100;
    return `${p > 0 ? "+" : "−"}${Math.abs(p).toLocaleString("id-ID", { maximumFractionDigits: 1 })}%`;
  }

  let program = $derived.by(() => {
    const daftar: { kode: string; uraian: string; sub: Sub[] }[] = [];
    for (const s of sub) {
      let p = daftar.find(x => x.kode === s.program_kode);
      if (!p) daftar.push(p = { kode: s.program_kode, uraian: s.program_uraian, sub: [] });
      p.sub.push(s);
    }
    return daftar;
  });
  let totalPagu = $derived(jumlah(sub, s => s.pagu));
  let totalMaju = $derived(jumlah(sub, prakiraan));
  let berisi = $derived(sub.filter(s => isian[s.master_id] !== "").length);
  let tanpaPersen = $derived(JENIS.every(({ kunci }) => !Number(persen[kunci])));

  async function semuaKeHitungan() {
    if (!(await tanya(`Kosongkan ${berisi} angka yang Anda isi sendiri? Semua sub kegiatan kembali memakai hitungan.`))) return;
    try {
      await invoke("simpan_nilai_prakiraan", { anggaranId, nilai: sub.map(s => [s.master_id, null]) });
      await muat();
    } catch (e) { toast.error(String(e)); }
  }

  async function periksaTempelan() {
    try { hasil = await invoke<Tempelan>("baca_tempelan_prakiraan", { anggaranId, teks }); }
    catch (e) { toast.error(String(e)); }
  }

  async function simpanTempelan() {
    if (!hasil) return;
    sibuk = true;
    try {
      await invoke("simpan_nilai_prakiraan", { anggaranId, nilai: hasil.baris.map(b => [b.master_id, b.nilai]) });
      const n = hasil.baris.length;
      await muat();
      tutupTempel();
      toast.success(`${n} sub kegiatan terisi`);
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  function tutupTempel() { menempel = false; teks = ""; hasil = null; }

  async function ekspor() {
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const outputPath = await save({ filters: [{ name: "Excel", extensions: ["xlsx"] }], defaultPath: `Prakiraan Maju ${tahun + 1}.xlsx` });
      if (!outputPath) return;
      const n = await invoke<number>("export_prakiraan_maju", { anggaranId, outputPath });
      toast.success(`${n} sub kegiatan tersimpan ke Excel`);
    } catch (e) { toast.error(String(e)); }
  }
</script>

<div class="page-header">
  <h2>Prakiraan maju{tahun ? ` ${tahun + 1}` : ""}</h2>
  <p>{tahun ? `Untuk isian Alokasi ${tahun + 1} di RKA ${tahun}` : ""}</p>
</div>

{#if memuat}
  <p class="redup">Memuat...</p>
{:else if anggaranId === null}
  <div class="card kosong"><p>Belum ada tahun anggaran aktif.</p><a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a></div>
{:else if sub.length === 0}
  <div class="card kosong"><p>Belum ada sub kegiatan di anggaran {tahun}. Prakiraan maju dihitung dari pagunya.</p><a href="/anggaran/sub" class="btn btn-primary">Buka Rincian Belanja</a></div>
{:else}
  <div class="atas">
    <div><span>Pagu {tahun}</span><b>{formatRp(totalPagu)}</b></div>
    <div><span>Prakiraan {tahun + 1}</span><b>{formatRp(totalMaju)}</b></div>
    <div><span>Selisih</span><b>{formatRp(totalMaju - totalPagu)}</b> <span class="sebaris">{beda(totalMaju, totalPagu)}</span></div>
    <div class="aksi">
      <MenuTombol label="Lainnya">
        <button class="pilihan-menu" onclick={() => menempel = true}>Tempel angka dari spreadsheet</button>
        {#if berisi}<button class="pilihan-menu" onclick={semuaKeHitungan}>Kembalikan semua ke hitungan</button>{/if}
      </MenuTombol>
      <button class="btn btn-primary" onclick={ekspor}>Ekspor Excel</button>
    </div>
  </div>

  <div class="card persen">
    <strong>Kenaikan dari {tahun} ke {tahun + 1}</strong>
    <div class="kotak">
      {#each JENIS as j (j.kunci)}
        <label>{j.label}<InputRupiah awalan="" placeholder="0" bind:value={persen[j.kunci]} onblur={simpanPersen} onkeydown={enter} /></label>
      {/each}
    </div>
    <p class="kecil redup">
      {#if tanpaPersen}Persennya belum diisi, jadi hitungannya masih sama dengan pagu {tahun}.
      {:else}Pagu tiap sub kegiatan dinaikkan menurut susunan rinciannya. Yang belum dirinci memakai persen barang dan jasa.{/if}
    </p>
  </div>

  <p class="kecil redup petunjuk">
    Angka redup adalah hasil hitungan. Ketik angka lain untuk menggantinya, atau 0 kalau tidak dianggarkan lagi di {tahun + 1}.
    {#if berisi}{berisi} dari {sub.length} sub kegiatan memakai angka sendiri.{/if}
  </p>

  <div class="card daftar">
    <table>
      <thead><tr><th>Sub kegiatan</th><th class="kanan">Pagu {tahun}</th><th class="kanan isi">Prakiraan {tahun + 1}</th><th class="kanan beda">Beda</th></tr></thead>
      {#each program as p (p.kode)}
        {@const pagu = jumlah(p.sub, s => s.pagu)}
        {@const maju = jumlah(p.sub, prakiraan)}
        <tbody>
          <tr class="program"><td>{p.uraian}</td><td class="kanan">{formatRp(pagu)}</td><td class="kanan">{formatRp(maju)}</td><td class="kanan">{beda(maju, pagu)}</td></tr>
          {#each p.sub as s, i (s.id)}
            {@const k = jalur($namaJalur, s.kode)?.kegiatan}
            {#if k && k.kode !== jalur($namaJalur, p.sub[i - 1]?.kode)?.kegiatan.kode}
              {@const isi = p.sub.filter(x => x.kode.startsWith(k.kode + "."))}
              {@const [paguK, majuK] = [jumlah(isi, s => s.pagu), jumlah(isi, prakiraan)]}
              <tr class="kegiatan"><td title={k.kode}>{k.nama}</td><td class="kanan">{formatRp(paguK)}</td><td class="kanan">{formatRp(majuK)}</td><td class="kanan">{beda(majuK, paguK)}</td></tr>
            {/if}
            <tr>
              <td><a href="/anggaran/sub/{s.id}">{s.uraian}</a><span class="kode">{s.kode}</span></td>
              <td class="kanan">{formatRp(s.pagu)}</td>
              <td class="isi">
                <InputRupiah aria-label="Prakiraan {tahun + 1} {s.uraian}" placeholder={tulisAngka(s.hitungan)}
                  bind:value={() => isian[s.master_id] ?? "", v => isian[s.master_id] = v} onblur={() => simpanNilai(s)} onkeydown={enter} />
                {#if isian[s.master_id] !== ""}<button class="tautan" onclick={() => kembalikan(s)}>Pakai hitungan {formatRp(s.hitungan)}</button>{/if}
              </td>
              <td class="kanan">{prakiraan(s) === 0 && s.pagu > 0 ? "Tidak lanjut" : beda(prakiraan(s), s.pagu)}</td>
            </tr>
          {/each}
        </tbody>
      {/each}
    </table>
  </div>
{/if}

<Modal open={menempel} judul="Tempel angka dari spreadsheet" lebar={720} onclose={tutupTempel}>
  {#if !hasil}
    <p class="info">Salin baris yang berisi kode sub kegiatan dan nominal {tahun + 1} di kolom terakhir, misalnya dari RKA Rekap Belanja, lalu tempel di bawah.</p>
    <textarea class="input" rows="12" aria-label="Tempelan" bind:value={teks} placeholder={"2.13.01.2.01.0001\tPenyusunan Dokumen Perencanaan\t1.000.000"}></textarea>
    <div class="aksi bawah">
      <button class="btn btn-primary" disabled={!teks.trim()} onclick={periksaTempelan}>Periksa</button>
      <button class="btn btn-ghost" onclick={tutupTempel}>Batal</button>
    </div>
  {:else}
    <p class="info">{hasil.baris.length} sub kegiatan terbaca, jumlahnya <strong>{formatRp(hasil.baris.reduce((n, b) => n + b.nilai, 0))}</strong>. Belum ada yang disimpan.</p>
    {#if hasil.nol}<p class="info">{hasil.nol} baris bernilai nol dilewati, karena nol di RKA biasanya berarti belum diisi.</p>{/if}
    {#if hasil.tidak_dikenal.length}<p class="info awas">Tidak ada di anggaran {tahun}: {hasil.tidak_dikenal.join(", ")}</p>{/if}
    <div class="pratinjau">
      {#each hasil.baris as b (b.master_id)}<div><span>{b.uraian}<span class="kode">{b.kode}</span></span><b>{formatRp(b.nilai)}</b></div>{/each}
    </div>
    <div class="aksi bawah">
      <button class="btn btn-primary" disabled={sibuk || !hasil.baris.length} onclick={simpanTempelan}>Simpan</button>
      <button class="btn btn-ghost" onclick={() => hasil = null}>Kembali</button>
    </div>
  {/if}
</Modal>

<style>
  .redup { color: var(--text-2); }
  .kecil { font-size: 12px; }
  .info { margin-bottom: 10px; font-size: 13px; color: var(--text-2); }
  .awas { color: var(--warning); }
  .kosong { padding: 40px; text-align: center; font-size: 13px; color: var(--text-2); }
  .kosong .btn { margin-top: 16px; }
  .atas { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 32px; margin-bottom: 16px; font-variant-numeric: tabular-nums; }
  .atas span { display: block; font-size: 12px; color: var(--text-2); }
  .atas .sebaris { display: inline; }
  .atas b { font-size: 17px; }
  .aksi { display: flex; gap: 8px; margin-left: auto; }
  .aksi.bawah { margin: 12px 0 0; }
  .persen { padding: 14px 16px; margin-bottom: 14px; font-size: 13px; }
  .kotak { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin: 10px 0; }
  .kotak label { font-size: 12px; color: var(--text-2); }
  .petunjuk { margin-bottom: 8px; }
  .daftar { overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; font-weight: 600; color: var(--text-2); background: var(--surface-2); }
  tbody:last-child tr:last-child td { border-bottom: none; }
  .kegiatan td { padding-top: 12px; font-weight: 600; color: var(--text-2); }
  .program td { font-weight: 600; background: var(--surface-2); }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .isi { width: 230px; }
  .beda { width: 100px; }
  /* Placeholder di sini angka hasil hitungan, jadi harus terbaca */
  .isi :global(input::placeholder) { color: var(--text-2); opacity: 1; }
  td a:hover { color: var(--accent); }
  .kode { display: block; margin-top: 2px; font-family: monospace; font-size: 12px; color: var(--text-2); }
  .tautan { display: block; margin: 3px 0 0 auto; padding: 0; border: none; background: none; color: var(--accent); font: inherit; font-size: 12px; white-space: nowrap; cursor: pointer; }
  .tautan:hover { text-decoration: underline; }
  textarea { font-family: monospace; font-size: 12px; resize: vertical; white-space: pre; }
  .pratinjau { max-height: 44vh; overflow-y: auto; padding: 0 12px; border: 1px solid var(--border); border-radius: 6px; }
  .pratinjau div { display: flex; justify-content: space-between; gap: 14px; padding: 7px 0; font-size: 13px; font-variant-numeric: tabular-nums; }
</style>
