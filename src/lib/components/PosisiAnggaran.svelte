<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";
  import { ujiCobaAktif } from "$lib/stores/ruang-kerja";
  import { adalahPergeseran, barisDasar, formatTanggal, type JenisTag, type Penetapan, type SuratEdaran } from "$lib/tag";
  import { LANGKAH, posisiSekarang, type KunciLangkah, type Langkah } from "$lib/tahap";
  import LencanaTag from "./LencanaTag.svelte";

  interface Props {
    anggaranId: number;
    tahap: string;
    penetapan: Penetapan[];
    suratEdaran: SuratEdaran[];
    onberitag: (jenis: JenisTag) => void;
    onperbaiki: (tag: Penetapan) => void;
    /** Dipanggil setelah tahap atau Surat Edaran berubah */
    onberubah: () => Promise<void>;
  }
  let { anggaranId, tahap, penetapan, suratEdaran, onberitag, onperbaiki, onberubah }: Props = $props();

  let posisi = $derived(posisiSekarang(tahap, penetapan));
  /** null berarti mengikuti posisi sekarang, tanpa rinciannya */
  let dipilih = $state<KunciLangkah | null>(null);
  let dilihat = $derived(LANGKAH.find(l => l.kunci === dipilih) ?? posisi);
  let tagDilihat = $derived(penetapan.filter(p =>
    dilihat.tag !== null && (p.jenis === dilihat.tag || p.jenis === `PERGESERAN_${dilihat.tag}`)).toReversed());
  let bisaPindah = $derived(dilihat.kunci !== posisi.kunci && posisiSekarang(dilihat.tahap, penetapan).kunci === dilihat.kunci);

  let sibuk = $state(false);
  let menambahSE = $state(false);
  let formSE = $state({ jenis: "normal", nomor: "", tanggal: "", catatan: "" });

  /** Dicentang hanya kalau dasar hukumnya lengkap */
  function keadaan(l: Langkah): "sah" | "kurang" | null {
    const tag = penetapan.filter(p => p.jenis === l.tag);
    if (!tag.length) return null;
    return tag.some(p => !p.kurang.length) ? "sah" : "kurang";
  }

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); await onberubah(); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const pindah = () => jalankan(async () => {
    const tujuan = dilihat;
    await invoke("update_tahap_anggaran", { id: anggaranId, tahap: tujuan.tahap });
    dipilih = null;
    toast.success(`Posisi pindah ke ${tujuan.label}. Isi saat ini direkam otomatis.`);
  });

  const simpanSE = () => jalankan(async () => {
    await invoke("buat_surat_edaran", {
      input: { anggaran_id: anggaranId, ...formSE, nomor: formSE.nomor.trim(), catatan: formSE.catatan || null },
    });
    formSE = { jenis: "normal", nomor: "", tanggal: "", catatan: "" };
    menambahSE = false;
    toast.success("Surat Edaran ditambahkan");
  });

  async function hapusSE(se: SuratEdaran) {
    if (!(await tanya(`Hapus Surat Edaran ${se.nomor}?`))) return;
    await jalankan(() => invoke("hapus_surat_edaran", { id: se.id }));
  }
</script>

<section class="card">
  <h3>Posisi sekarang</h3>
  <ol>
    {#each LANGKAH as l, i (l.kunci)}
      {@const k = keadaan(l)}
      {@const kini = l.kunci === posisi.kunci}
      <li class:lewat={i <= LANGKAH.indexOf(posisi)}>
        <button
          type="button" class:kini class:dilihat={l.kunci === dilihat.kunci} aria-pressed={l.kunci === dilihat.kunci}
          aria-current={kini ? "step" : undefined} title={l.arti} style="--warna:{l.warna};"
          onclick={() => { dipilih = dipilih === l.kunci ? null : l.kunci; menambahSE = false; }}
        >
          <span class="bulat" class:sah={k === "sah"} class:kurang={k === "kurang"} aria-hidden="true">{k === "sah" ? "✓" : k === "kurang" ? "!" : i + 1}</span>
          <span class="nama-langkah">{l.label}</span>
          <span class="kecil">{kini ? "Di sini" : k === "sah" ? "Sah" : k === "kurang" ? "Belum lengkap" : " "}</span>
        </button>
      </li>
    {/each}
  </ol>

  <div class="rinci">
    <div class="baris">
      <p><strong>{dilihat.label}.</strong> {dilihat.arti}</p>
      {#if bisaPindah}
        <button class="btn btn-ghost" disabled={sibuk} onclick={pindah}>Pindah ke {dilihat.label}</button>
      {:else if dilihat.tag && dipilih === null}
        <button class="btn btn-ghost" onclick={() => dipilih = posisi.kunci}>{dilihat.kunci === "rka" ? "Surat Edaran dan tag" : "Dasar hukum dan tag"}</button>
      {/if}
    </div>

    {#if dipilih !== null}
      {#if dilihat.kunci === "rka"}
        <div class="baris bagian">
          <span class="kepala">Surat Edaran</span>
          {#if !menambahSE}<button class="btn btn-ghost" onclick={() => menambahSE = true}>Tambah Surat Edaran</button>{/if}
        </div>
        {#if menambahSE}
          <form onsubmit={(e) => { e.preventDefault(); simpanSE(); }}>
            <label>Jenis
              <select class="input" bind:value={formSE.jenis}>
                <option value="normal">Normal</option>
                <option value="perubahan">Perubahan</option>
              </select>
            </label>
            <label class="lebar">Nomor<input class="input" bind:value={formSE.nomor} /></label>
            <label>Tanggal<input class="input" type="date" bind:value={formSE.tanggal} /></label>
            <label class="lebar">Catatan (boleh kosong)<input class="input" bind:value={formSE.catatan} /></label>
            <button class="btn btn-primary" disabled={sibuk || !formSE.nomor.trim() || !formSE.tanggal}>Simpan</button>
            <button type="button" class="btn btn-ghost" onclick={() => menambahSE = false}>Batal</button>
          </form>
        {/if}
        {#each suratEdaran as se (se.id)}
          <div class="baris isi">
            <span class="nama">{se.nomor}<span class="kecil blok">{formatTanggal(se.tanggal)}{se.jenis === "perubahan" ? ", perubahan" : ""}{se.catatan ? `, ${se.catatan}` : ""}</span></span>
            <button class="btn btn-ghost" disabled={sibuk} onclick={() => hapusSE(se)}>Hapus</button>
          </div>
        {:else}
          {#if !menambahSE}<p class="kecil">Belum ada. Tambahkan saat Surat Edaran Kepala Daerah terbit.</p>{/if}
        {/each}
      {/if}

      {#if dilihat.tag}
        {@const jenis = dilihat.tag}
        <div class="baris bagian">
          <span class="kepala">Tag resmi {jenis}</span>
          {#if !$ujiCobaAktif}<button class="btn btn-ghost" onclick={() => onberitag(jenis)}>Beri tag {jenis}</button>{/if}
        </div>
        {#each tagDilihat as p (p.id)}
          <div class="baris isi">
            <LencanaTag tag={p} />
            <span class="nama">
              {#if p.nomor && (p.jenis === "DPA" || p.jenis === "DPPA" || adalahPergeseran(p))}<strong class="blok">{p.nomor}</strong>{/if}
              {#each barisDasar(p) as baris}<span class="kecil blok">{baris}</span>{/each}
              {#if p.kurang.length}<span class="kecil blok perhatian">Belum lengkap: {p.kurang.join(", ")}</span>{/if}
            </span>
            <button class="btn btn-ghost" onclick={() => onperbaiki(p)}>{p.kurang.length ? "Lengkapi" : "Perbaiki"}</button>
          </div>
        {:else}
          <p class="kecil">Belum ada. Tag mengunci salinan anggaran yang sudah punya dasar hukum, dan memberi centang pada langkah ini.</p>
        {/each}
        {#if $ujiCobaAktif}
          <p class="kecil">Tag hanya untuk anggaran utama. Terapkan uji cobanya dulu, atau beri tag pada rekam anggaran utama di Riwayat.</p>
        {/if}
      {/if}

      {#if LANGKAH.indexOf(dilihat) >= 2}
        <p class="kecil bagian">Ada harga yang belum ada di SHS resmi? <a href="/alat/usulan-shs">Buat usulan SHS</a>. Setelah diajukan, harganya bisa dipakai lewat SHS Rencana, juga untuk pergeseran dan DPPA.</p>
        <p class="kecil bagian">SHS resmi sudah terbit? <a href="/anggaran/petakan">Ganti harga SHS rencana ke SHS resmi</a></p>
      {/if}
    {/if}
  </div>
</section>

<style>
  section { padding: 16px; margin-bottom: 16px; font-size: 13px; }
  h3 { font-size: 13px; font-weight: 600; margin-bottom: 12px; }
  ol { display: grid; grid-template-columns: repeat(6, 1fr); list-style: none; }
  li { position: relative; }
  li + li::before {
    content: ""; position: absolute; top: 21px; left: calc(-50% + 18px); right: calc(50% + 18px);
    height: 2px; background: var(--border);
  }
  li.lewat::before { background: var(--accent); }
  li button {
    display: flex; flex-direction: column; align-items: center; width: 100%; padding: 8px 4px;
    border: none; border-radius: 8px; background: none; color: var(--text-2); font: inherit; cursor: pointer;
  }
  li button:hover .nama-langkah { color: var(--text); text-decoration: underline; }
  li button:focus-visible { outline: 2px solid var(--accent); }
  .bulat {
    display: grid; place-items: center; width: 28px; height: 28px; margin-bottom: 4px; border-radius: 50%;
    border: 2px solid var(--border); background: var(--surface); font-size: 12px; font-weight: 700;
  }
  .kini .bulat { border-color: var(--warna); background: var(--warna); color: #fff; }
  .bulat.sah { border-color: var(--success); background: var(--success); color: var(--on-success); }
  .bulat.kurang { border-color: var(--warning); color: var(--warning); background: var(--surface); }
  .kini .nama-langkah { color: var(--text); font-weight: 700; }
  .dilihat .nama-langkah { color: var(--text); text-decoration: underline; text-underline-offset: 4px; }
  .rinci { margin-top: 8px; padding: 12px 14px; border-radius: 8px; background: var(--surface-2); }
  .kecil { font-size: 11px; color: var(--text-2); }
  .kecil a { color: var(--accent); }
  .blok { display: block; }
  .perhatian { color: var(--warning); }
  .baris { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .bagian { margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--border); }
  .kepala { font-size: 12px; font-weight: 600; }
  .isi { padding: 6px 0; }
  .nama { flex: 1; min-width: 0; overflow-wrap: anywhere; font-size: 12px; }
  .btn { font-size: 11px; padding: 4px 10px; }
  form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; margin: 8px 0; }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 11px; color: var(--text-2); }
  .lebar { flex: 1; min-width: 180px; }
  .rinci .input { background-color: var(--surface); }
</style>
