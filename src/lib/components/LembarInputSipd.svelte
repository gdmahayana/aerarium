<script lang="ts">
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";
  import { tulisAngka } from "$lib/angka";
  import { salin } from "$lib/salin";
  import { muatPilihanSumber } from "$lib/sumber";
  import AnggapSama from "$lib/components/AnggapSama.svelte";
  import { cocokkanSipd, isianWaktu, kecilItem, pengaruh, tulisSelisih, tulisWaktu, type ItemSipd, type SubSipd } from "$lib/sipd";

  interface Props {
    /** Kunci kondisi yang akan diketik ke SIPD */
    rencana: string;
    /** Kunci kondisi yang dianggap isi SIPD bila ekspornya belum ada. Kosong = tidak ada. */
    dasar: string;
    /** Halaman yang membuka lembar ini */
    kembali: { href: string; label: string };
  }
  let { rencana, dasar, kembali }: Props = $props();

  interface Isian {
    nama: string;
    nilai: string;
    /** Yang disalin bila berbeda dari yang ditampilkan */
    salinan?: string;
    /** Harus diubah di SIPD; nilai lamanya ada di `lama` */
    ubah: boolean;
    lama?: string;
    catatan?: string;
  }

  let loading = $state(true);
  let anggaranId = $state<number | null>(null);
  let labelRencana = $state("");
  let labelDasar = $state("");
  /** Sub kegiatan yang isi SIPD-nya diambil dari ekspor, bukan dari kondisi dasar */
  let berekspor = $state(0);
  let daftar = $state<{ sub: SubSipd; item: ItemSipd[] }[]>([]);
  let sembunyikan = $state(false);
  let menyimpan = $state("");
  /** Item ubahan yang semua isiannya sedang ditampilkan */
  let lengkap = $state<Record<string, boolean>>({});

  async function muat() {
    try {
      const data = await muatPilihanSumber();
      if (!data) return;
      anggaranId = data.anggaranId;
      const hasil = await cocokkanSipd(data.pilihan, rencana, dasar);
      labelRencana = hasil.label_rencana;
      labelDasar = data.pilihan.find(p => p.kunci === dasar)?.label ?? "";
      berekspor = hasil.sub_kegiatan.filter(s => s.unggahan).length;
      const jumlah = (item: ItemSipd[]) => item.filter(i => !i.terlihat).reduce((n, i) => n + pengaruh(i), 0);
      // Yang mengurangi didahulukan, supaya total rincian tidak sempat melewati batasan pagu
      daftar = hasil.sub_kegiatan
        .map(sub => ({
          sub,
          // Yang sudah terlihat di ekspor tetap ditampilkan, tercentang, di bawah yang belum
          item: [...sub.item.filter(i => i.status !== "selesai" || i.terlihat), ...sub.terhapus]
            .sort((a, b) => Number(a.terlihat) - Number(b.terlihat) || pengaruh(a) - pengaruh(b)),
        }))
        .filter(d => d.item.length)
        .sort((a, b) => jumlah(a.item) - jumlah(b.item));
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  }
  onMount(muat);

  let semua = $derived(daftar.flatMap(d => d.item));
  const beres = (i: ItemSipd) => i.diketik || i.terlihat;
  let sisa = $derived(semua.filter(i => !beres(i)));
  let semuaKecil = $derived(sisa.flatMap(kecilItem));
  let jumlahTerlihat = $derived(semua.filter(i => i.terlihat).length);
  let kurang = $derived(sisa.map(pengaruh).filter(n => n < 0).reduce((a, b) => a + b, 0));
  let tambah = $derived(sisa.map(pengaruh).filter(n => n > 0).reduce((a, b) => a + b, 0));

  async function tandai(i: ItemSipd, diketik: boolean) {
    menyimpan = i.kunci;
    try {
      await invoke("centang_sipd", { anggaranId, kunci: i.kunci, waktu: diketik ? isianWaktu(Date.now()) : null });
      i.diketik = diketik;
    } catch (e) {
      toast.error(String(e));
    } finally {
      menyimpan = "";
    }
  }

  const TINDAKAN = { belum_diinput: "Tambah", berbeda: "Ubah", hanya_sipd: "Hapus", selesai: "" };

  /** Isian satu item, berurutan seperti formulir rincian belanja di SIPD. */
  function isian(i: ItemSipd): Isian[] {
    const r = i.rencana;
    if (!r) return [];
    const baru = i.status === "belum_diinput";
    const beda = (nama: string) => i.beda.find(b => b.isian === nama);
    const satu = (nama: string, nilai: string, dari = nama, lain: Partial<Isian> = {}): Isian =>
      ({ nama, nilai, ubah: baru || !!beda(dari), lama: beda(dari)?.sipd, ...lain });

    const hasil: Isian[] = [];
    if (i.objek) hasil.push({ nama: "Objek belanja", nilai: i.objek, ubah: baru });
    hasil.push({ nama: "Rekening", nilai: `${i.kode_rekening} ${i.uraian_rekening}`, salinan: i.kode_rekening, ubah: baru });
    hasil.push(satu("Sumber dana", i.kode_dana ? `${i.kode_dana} ${i.sumber_dana}` : i.sumber_dana || "(belum diisi di rencana)", "Sumber dana", i.kode_dana ? { salinan: i.kode_dana } : {}));
    if (baru) hasil.push({ nama: "Jenis pengelompokan", nilai: i.jenis_kelompok === "pemaketan" ? "Pemaketan Kerja" : "Pengelompokan Belanja", ubah: true });
    hasil.push(satu("Uraian pengelompokan", i.kelompok, "Kelompok"));
    const harga = { salinan: String(r.harga).replace(".", ",") };
    if (i.gaji) {
      hasil.push(satu("Harga satuan", tulisAngka(r.harga), "Harga", harga));
    } else {
      const spek = i.spesifikasi && i.spesifikasi !== "-" ? ` (${i.spesifikasi})` : "";
      const kode = i.shs?.resmi ? i.shs.kode : null;
      const lamaKomponen = [beda("Uraian")?.sipd, beda("Spesifikasi")?.sipd].filter(Boolean).join(", ") || undefined;
      hasil.push({
        nama: "Komponen", nilai: `${kode ? kode + " " : ""}${i.uraian}${spek}`, salinan: kode ?? i.uraian,
        ubah: baru || !!lamaKomponen || !!beda("Harga"), lama: lamaKomponen,
        catatan: i.shs?.kode_lain.length ? `Ada ${i.shs.kode_lain.length} kode lain untuk barang dan harga yang sama` : undefined,
      });
      hasil.push(satu("Harga satuan", tulisAngka(r.harga), "Harga", {
        ...harga,
        catatan: baru || beda("Harga") ? "Terkunci di SIPD mengikuti komponen. Pilih komponen dengan harga ini." : undefined,
      }));
      if (baru || r.ppn || beda("PPN")) hasil.push(satu("Pajak", r.ppn ? `Centang pajak ${tulisAngka(r.ppn)}%` : "Tanpa pajak", "PPN"));
    }
    hasil.push(satu("Keterangan", i.keterangan));
    hasil.push(satu("Koefisien", r.koefisien));
    return hasil;
  }
</script>

{#snippet asal()}
  Rencana: {labelRencana}.
  {#if labelDasar}
    Isi SIPD dianggap sama dengan {labelDasar}{berekspor ? `, kecuali ${berekspor} sub kegiatan yang memakai ekspor SIPD terakhirnya` : ""}.
  {/if}
{/snippet}

<div class="page-header">
  <div><a href={kembali.href} style="font-size:12px; color:var(--text-3); text-decoration:none;">← {kembali.label}</a></div>
  <h2>Lembar input SIPD</h2>
  <p>Klik isian untuk menyalinnya. Yang mengurangi belanja didahulukan supaya batasan pagu tidak terlewati.</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if semua.length === 0}
  <div class="card" style="padding:48px; text-align:center; font-size:13px; color:var(--text-2);">
    <p style="margin-bottom:4px;">Tidak ada yang perlu diketik.</p>
    <p class="kecil" style="margin-bottom:12px;">{@render asal()}</p>
    <a class="btn btn-primary" href={kembali.href}>Kembali</a>
  </div>
{:else}
  <div class="card ringkas">
    <div>
      <div class="kecil">Sudah diketik</div>
      <div class="besar">{semua.length - sisa.length} dari {semua.length} item</div>
      {#if jumlahTerlihat}<div class="kecil">{jumlahTerlihat} terlihat di ekspor SIPD</div>{/if}
    </div>
    <div><div class="kecil">Pengurangan tersisa</div><div class="besar">{kurang ? tulisSelisih(kurang) : "—"}</div></div>
    <div><div class="kecil">Penambahan tersisa</div><div class="besar">{tambah ? tulisSelisih(tambah) : "—"}</div></div>
    <label class="pilih"><input type="checkbox" bind:checked={sembunyikan} /> Sembunyikan yang sudah diketik</label>
  </div>
  <p class="kecil" style="margin-bottom:12px;">
    {@render asal()}
    {#if jumlahTerlihat === semua.length}<strong style="color:var(--success);">Semua sudah terlihat di ekspor SIPD.</strong>
    {:else if sisa.length === 0}<strong style="color:var(--success);">Semua sudah diketik. <a href="/anggaran/bandingkan/sipd?rencana={rencana}&dasar={dasar}">Unggah ekspor SIPD yang baru</a> untuk memastikannya.</strong>{/if}
  </p>

  <div style="display:flex; flex-direction:column; gap:12px;">
    {#each daftar as d (d.sub.kode)}
      {@const tampil = sembunyikan ? d.item.filter(i => !beres(i)) : d.item}
      {#if tampil.length}
        <div class="card" style="overflow:hidden;">
          <div class="kepala-sub">
            <JalurKegiatan kode={d.sub.kode} />
            <button class="salin" title="Klik untuk menyalin kode" onclick={() => salin(d.sub.kode, `Kode ${d.sub.kode}`)}>{d.sub.kode}</button>
            <div style="font-size:13px; font-weight:600;">{d.sub.uraian}</div>
            {#if d.sub.unggahan}<div class="kecil">Isi SIPD menurut ekspor {tulisWaktu(d.sub.unggahan.waktu_ekspor)}</div>{/if}
          </div>
          {#each tampil as i (i.kunci)}
            <div class="item" class:selesai={beres(i)}>
              <div class="kepala-item">
                <div style="min-width:0;">
                  <span class="tindakan">{TINDAKAN[i.status]}</span>
                  <span class="nama">{i.gaji ? i.uraian_rekening : i.uraian}</span>
                </div>
                <div class="pengaruh">{#if i.terlihat}{i.rencana ? formatRp(i.rencana.total) : `${formatRp(i.sipd?.total ?? 0)} dihapus`}{:else}{formatRp(i.sipd?.total ?? 0)} → {formatRp(i.rencana?.total ?? 0)} <strong>({tulisSelisih(pengaruh(i))})</strong>{/if}</div>
                <label class="pilih">
                  <input type="checkbox" checked={beres(i)} disabled={i.terlihat || menyimpan === i.kunci}
                    onchange={(e) => tandai(i, e.currentTarget.checked)} /> {i.terlihat ? "Terlihat di SIPD" : "Sudah diketik"}
                </label>
              </div>
              {#if !beres(i)}
                {#if i.tanda_gugur}<div class="catatan">Pernah ditandai sudah diketik, tetapi ekspor sesudahnya belum menunjukkannya. Periksa lagi di SIPD.</div>{/if}
                {#if i.dugaan}<div class="catatan">Dipasangkan karena mirip. Periksa apakah memang item yang sama di SIPD.</div>{/if}
                {#if anggaranId !== null}<AnggapSama {anggaranId} kecil={kecilItem(i)} semua={semuaKecil} onubah={muat} />{/if}
                {#if i.rencana}
                  {@const semuaIsian = isian(i)}
                  {@const letak = i.status === "berbeda" && !lengkap[i.kunci]}
                  {#if letak}
                    <!-- Item yang diubah sudah ada di SIPD, jadi cukup letaknya dan isian yang berganti -->
                    <div class="letak">
                      <button class="salin" title="Klik untuk menyalin kode rekening" onclick={() => salin(i.kode_rekening, "Rekening")}>{i.kode_rekening} {i.uraian_rekening}</button>
                      › {i.kelompok}{i.keterangan.trim().toLowerCase() === i.kelompok.trim().toLowerCase() ? "" : ` › ${i.keterangan}`}
                    </div>
                  {/if}
                  <dl class:baru={!letak}>
                    {#each semuaIsian.filter(f => !letak || f.ubah) as f}
                      <div>
                        <dt>{f.nama}</dt>
                        <dd class:ubah={f.ubah && i.status === "berbeda"}>
                          <button class="salin" title="Klik untuk menyalin" onclick={() => salin(f.salinan ?? f.nilai, f.nama)}>{f.nilai}</button>
                          {#if f.lama}<span class="kecil">sekarang {f.lama}</span>{/if}
                          {#if f.catatan}<div class="catatan">{f.catatan}</div>{/if}
                        </dd>
                      </div>
                    {/each}
                  </dl>
                  {#if i.status === "berbeda"}
                    <button class="tautan" onclick={() => lengkap[i.kunci] = !lengkap[i.kunci]}>{letak ? "Lihat semua isian" : "Hanya yang berubah"}</button>
                  {/if}
                {:else}
                  <div class="kecil" style="margin-top:6px;">
                    Tidak ada di rencana. Letaknya di SIPD: {i.kode_rekening} {i.uraian_rekening} › # {i.kelompok} › {i.keterangan},
                    {i.sipd?.koefisien} × {tulisAngka(i.sipd?.harga)}
                  </div>
                {/if}
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .kecil { font-size:12px; color: var(--text-3); }
  .besar { font-size: 15px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .ringkas { display: flex; align-items: center; gap: 32px; flex-wrap: wrap; padding: 14px 16px; margin-bottom: 8px; }
  .ringkas .pilih { margin-left: auto; }
  .pilih { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-2); cursor: pointer; white-space: nowrap; }
  .kepala-sub { padding: 10px 16px; background: var(--surface-2); }
  .kepala-sub .salin { font-family: monospace; font-size: 12px; color: var(--text-3); }
  .item { padding: 12px 16px; border-top: 1px solid var(--border); }
  .kepala-item { display: flex; align-items: baseline; gap: 16px; font-size: 13px; }
  .kepala-item > :first-child { flex: 1; }
  .tindakan { font-size:12px; font-weight: 700; color: var(--accent); margin-right: 6px; }
  .nama { font-weight: 600; overflow-wrap: anywhere; }
  .selesai .nama, .selesai .pengaruh { color: var(--text-3); font-weight: 400; }
  .pengaruh { font-size: 12px; color: var(--text-2); font-variant-numeric: tabular-nums; }
  .letak { margin-top: 4px; font-size: 12px; color: var(--text-2); }
  dl { margin-top: 6px; font-size: 13px; }
  dl > div { display: grid; grid-template-columns: 150px minmax(0, 1fr); gap: 12px; padding: 2px 0; }
  dl.baru { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 24px; }
  dl.baru > div { display: block; }
  dl.baru dt { font-size: 12px; }
  .tautan { margin-top: 4px; padding: 0; border: none; background: none; color: var(--accent); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
  dt { color: var(--text-3); }
  dd { color: var(--text-2); overflow-wrap: anywhere; }
  dd.ubah .salin { color: var(--warning); font-weight: 700; }
  .catatan { font-size:12px; color: var(--warning); }
  .salin {
    padding: 0 4px; margin-left: -4px; border: none; border-radius: 3px; background: none; color: inherit;
    font: inherit; text-align: left; cursor: copy; user-select: text;
  }
  .salin:hover { background: var(--surface-2); color: var(--accent); }
</style>
