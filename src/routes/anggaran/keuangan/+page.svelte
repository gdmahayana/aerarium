<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { tulisPersen } from "$lib/ancer";
  import { tulisAngka } from "$lib/angka";
  import { formatRp, formatWaktu } from "$lib/format";
  import { bacaIsian, type IsianGaji } from "$lib/gaji";
  import { jaga, namaBulan, type DaftarKredit, type Jaga, type Kredit } from "$lib/kredit";
  import { tanya } from "$lib/stores/confirm";
  import { toast } from "$lib/stores/toast";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import TabRealisasi from "$lib/components/TabRealisasi.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";

  type Baris = Kredit & Jaga;
  type Saringan = "kurang" | "belum" | "semua";

  let memuat = $state(true);
  let sibuk = $state(false);
  let anggaranId = $state<number | null>(null);
  let tahun = $state(0);
  let data = $state<DaftarKredit | null>(null);
  let gaji = $state<IsianGaji | null>(null);
  let sumber = $state<"sipd" | "rincian">("sipd");
  let saringan = $state<Saringan>("semua");
  let cari = $state("");
  /** Sub kegiatan yang dibuka, dan rekening yang rincian bulannya ditampilkan */
  let buka = $state<Record<string, boolean>>({});
  let bukaBulan = $state<string | null>(null);

  const kunci = (k: Kredit) => `${k.kode_sub}|${k.kode}`;
  const terakhir = $derived(data?.laporan.at(-1)?.bulan ?? 0);
  const adaRincian = $derived(data?.baris.some(k => k.pagu_rincian !== null) ?? false);
  const semua = $derived.by<Baris[]>(() => {
    if (!data || !terakhir) return [];
    return data.baris.flatMap(k => {
      const pagu = sumber === "sipd" ? k.pagu_sipd : k.pagu_rincian;
      // Rekening tanpa pagu tetap ditampilkan kalau sudah dibelanjakan
      return pagu === null && Math.abs(k.realisasi) < 0.5 ? [] : [{ ...k, ...jaga(k, pagu ?? 0, terakhir, gaji) }];
    });
  });
  const kurang = $derived(semua.filter(b => b.status === "lewat" || b.status === "kurang"));
  const belum = $derived(semua.filter(b => b.status === "belum"));
  const total = $derived(jumlahkan(semua));
  const grup = $derived.by(() => {
    const kata = cari.trim().toLowerCase();
    const dasar = saringan === "kurang" ? kurang : saringan === "belum" ? belum : semua;
    const hasil = new Map<string, Baris[]>();
    for (const b of dasar) {
      if (kata && !`${b.kode_sub} ${b.uraian_sub} ${b.kode} ${b.uraian}`.toLowerCase().includes(kata)) continue;
      const isi = hasil.get(b.kode_sub);
      if (isi) isi.push(b); else hasil.set(b.kode_sub, [b]);
    }
    return [...hasil.values()];
  });
  // Daftar yang sudah disaring langsung terbuka
  const terbuka = (kode: string) => buka[kode] ?? (saringan !== "semua" || cari.trim() !== "");

  function jumlahkan(baris: Baris[]) {
    const n = (f: (b: Baris) => number) => baris.reduce((t, b) => t + f(b), 0);
    return { pagu: n(b => b.pagu), realisasi: n(b => b.realisasi), kurang: baris.filter(b => b.status === "lewat" || b.status === "kurang").length };
  }

  function keterangan(b: Baris): string {
    if (b.status === "lewat") return "Realisasi melewati pagu";
    if (b.status === "belum") return "Belum bisa diperkirakan";
    if (b.status === "kurang") return b.habis ? `Tidak cukup mulai ${b.habis}` : "Tidak cukup";
    return b.dasar === "selesai" ? "Selesai" : "Cukup";
  }
  const ASAL: Record<Jaga["dasar"], string> = {
    ditulis: "", gaji: "Dari Gaji & TPP", gaji_biasa: "Dari bulan biasanya", rutin: "Dari rata-rata", selesai: "", belum: "",
  };

  onMount(async () => {
    try {
      const t = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      tahun = t.tahun;
      const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id });
      const h = await invoke<{ isi: Record<string, unknown> | null }>("get_hitungan_gaji", { anggaranId: id });
      gaji = h.isi && bacaIsian(h.isi, t.tahun);
      anggaranId = id;
      await muat();
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muat() {
    data = await invoke<DaftarKredit>("get_kredit", { anggaranId });
  }

  async function unggah() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const paths = await open({ multiple: true, filters: [{ name: "LPJ dari SIPD", extensions: ["xlsx"] }] });
      if (!paths?.length) return;
      sibuk = true;
      const bulan = await invoke<number[]>("unggah_realisasi", { anggaranId, paths });
      await muat();
      toast.success(`Laporan ${bulan.map(namaBulan).join(", ")} tersimpan.`);
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  async function hapus(bulan: number) {
    if (!(await tanya(`Laporan ${namaBulan(bulan)} dihapus dari Aerarium. Berkas aslinya tidak ikut terhapus.`, { title: "Hapus laporan?" }))) return;
    try { await invoke("hapus_realisasi", { anggaranId, bulan }); await muat(); }
    catch (e) { toast.error(String(e)); }
  }

  /** Ketikan baru dipakai setelah pindah kotak, supaya barisnya tidak hilang dari saringan selagi diketik */
  let ketikan = $state<{ kunci: string; teks: string } | null>(null);

  async function tulisKebutuhan(b: Baris) {
    if (ketikan?.kunci !== kunci(b)) return;
    const { teks } = ketikan;
    ketikan = null;
    const asli = data?.baris.find(k => kunci(k) === kunci(b));
    if (!asli) return;
    asli.kebutuhan = teks === "" ? null : Number(teks);
    try { await invoke("simpan_kebutuhan_rekening", { anggaranId, kodeSub: b.kode_sub, kodeRekening: b.kode, setahun: asli.kebutuhan }); }
    catch (e) { toast.error(String(e)); }
  }
</script>

<TabRealisasi />
<div class="page-header kepala">
  <div>
    <h2>Realisasi Keuangan</h2>
    <p>Belanja yang sudah dibayar menurut LPJ bulanan SIPD, beserta penjagaan kredit untuk rekening yang akan kurang sebelum akhir tahun.</p>
  </div>
  {#if data?.laporan.length}
    <div class="aksi">
      <MenuTombol label="Laporan ({data.laporan.length})">
        {#each data.laporan as l}
          <button class="pilihan-menu" onclick={() => hapus(l.bulan)}>Hapus {namaBulan(l.bulan)}<br /><span class="kecil">Diunggah {formatWaktu(l.diunggah)}</span></button>
        {/each}
      </MenuTombol>
      <button class="btn btn-primary" disabled={sibuk} onclick={unggah}>{sibuk ? "Membaca..." : "Unggah laporan"}</button>
    </div>
  {/if}
</div>

{#if memuat}
  <p class="info">Memuat...</p>
{:else if anggaranId === null}
  <div class="card kosong"><p class="info">Belum ada tahun anggaran aktif.</p><a class="btn btn-primary" href="/tahun-anggaran">Buat tahun anggaran</a></div>
{:else if !data?.laporan.length}
  <div class="card kosong">
    <p class="info">Unduh LPJ Administratif (SPJ Fungsional) {tahun} dari SIPD dalam bentuk Excel, lalu unggah di sini. Beberapa bulan bisa dipilih sekaligus. Makin lengkap bulannya, makin banyak belanja rutin yang bisa diperkirakan.</p>
    <button class="btn btn-primary" disabled={sibuk} onclick={unggah}>{sibuk ? "Membaca..." : "Unggah laporan"}</button>
  </div>
{:else}
  <div class="card angka">
    <div><span>Pagu</span><b>{formatRp(total.pagu)}</b></div>
    <div><span>Realisasi sampai {namaBulan(terakhir)}</span><b>{formatRp(total.realisasi)}</b> <span class="sebaris">({tulisPersen(total.realisasi, total.pagu)})</span><a class="kecil" href="/anggaran/kas?lihat=realisasi">Bandingkan dengan anggaran kas</a></div>
    <div><span>Sisa pagu</span><b class:lebih={total.pagu - total.realisasi < -0.5}>{formatRp(total.pagu - total.realisasi)}</b></div>
    {#if adaRincian}
      <label>Pagu menurut
        <select class="input" bind:value={sumber}>
          <option value="sipd">Laporan SIPD {namaBulan(terakhir)}</option>
          <option value="rincian">{data.uji_coba ? `Uji coba "${data.uji_coba}"` : "Rincian di Aerarium"}</option>
        </select>
      </label>
    {/if}
  </div>

  <div class="cara">
    {#each [["semua", `Semua rekening (${semua.length})`], ["kurang", `Akan kurang (${kurang.length})`], ["belum", `Belum diperkirakan (${belum.length})`]] as [id, label]}
      <button class="btn btn-ghost" class:dipilih={saringan === id} aria-pressed={saringan === id} onclick={() => { saringan = id as Saringan; buka = {}; }}>{label}</button>
    {/each}
    <input class="input cari" type="search" placeholder="Cari sub kegiatan atau rekening" aria-label="Cari sub kegiatan atau rekening" bind:value={cari} />
  </div>
  <p class="info jarak">
    {#if terakhir >= 12}
      Laporan Desember dianggap sudah lengkap, jadi tidak ada lagi belanja yang diperkirakan.
    {:else}
      Bulan sesudah {namaBulan(terakhir)} diperkirakan dari rencana di Gaji & TPP, atau dari rata-rata bila belanjanya terlihat rutin. Untuk yang lain, tulis kebutuhan setahunnya.
    {/if}
  </p>

  {#if !grup.length}
    <div class="card kosong"><p class="info">{cari.trim() ? "Tidak ada yang cocok dengan pencarian ini." : saringan === "kurang" ? `Tidak ada rekening yang diperkirakan kurang.${belum.length ? ` ${belum.length} rekening belum bisa diperkirakan.` : ""}` : "Semua rekening sudah bisa diperkirakan."}</p></div>
  {:else}
    <div class="card daftar">
      <table>
        <thead><tr><th>Rekening</th><th class="kanan">Pagu</th><th class="kanan">Realisasi</th><th class="kanan">Sisa pagu</th><th class="kanan isi">Kebutuhan setahun</th><th class="kanan">Sisa akhir tahun</th></tr></thead>
        {#each grup as isi (isi[0].kode_sub)}
          {@const sub = isi[0]}
          {@const j = jumlahkan(isi)}
          <tbody>
            <tr class="sub">
              <td>
                <button class="lipat" aria-expanded={terbuka(sub.kode_sub)} onclick={() => buka[sub.kode_sub] = !terbuka(sub.kode_sub)}>
                  <span class="panah" aria-hidden="true">{terbuka(sub.kode_sub) ? "▾" : "▸"}</span>
                  <span><span class="kode">{sub.kode_sub}</span><br />{sub.uraian_sub}</span>
                </button>
              </td>
              <td class="kanan">{formatRp(j.pagu)}</td>
              <td class="kanan">{formatRp(j.realisasi)}<br /><span class="kecil">{tulisPersen(j.realisasi, j.pagu)}</span></td>
              <td class="kanan">{formatRp(j.pagu - j.realisasi)}</td>
              <td class="kanan" colspan="2">{#if j.kurang}<span class="lebih">{j.kurang} rekening akan kurang</span>{/if}</td>
            </tr>
            {#if terbuka(sub.kode_sub)}
              {#each isi as b (b.kode)}
                <tr>
                  <td class="anak">
                    <button class="lipat" title="Lihat realisasi per bulan" aria-expanded={bukaBulan === kunci(b)} onclick={() => bukaBulan = bukaBulan === kunci(b) ? null : kunci(b)}>
                      <span><span class="kode">{b.kode}</span><br />{b.uraian}</span>
                    </button>
                    {#if sumber === "sipd" && b.pagu_rincian !== null && Math.abs(b.pagu_rincian - b.pagu) >= 0.5}
                      <span class="kecil">Di rincian Aerarium {formatRp(b.pagu_rincian)}</span>
                    {/if}
                  </td>
                  <td class="kanan">{formatRp(b.pagu)}</td>
                  <td class="kanan">{formatRp(b.realisasi)}<br /><span class="kecil">{tulisPersen(b.realisasi, b.pagu)}</span></td>
                  <td class="kanan" class:lebih={b.sisa_pagu < -0.5}>{formatRp(b.sisa_pagu)}</td>
                  <td class="isi">
                    {#if b.dasar === "selesai"}<div class="kanan">-</div>{:else}
                      <InputRupiah aria-label="Kebutuhan setahun {b.uraian}" placeholder={b.otomatis === null ? "" : tulisAngka(Math.round(b.otomatis))}
                        onblur={() => tulisKebutuhan(b)}
                        bind:value={() => ketikan?.kunci === kunci(b) ? ketikan.teks : b.kebutuhan === null ? "" : String(b.kebutuhan), v => ketikan = { kunci: kunci(b), teks: v }} />
                      {#if ASAL[b.dasar]}<span class="kecil blok">{ASAL[b.dasar]}</span>{/if}
                    {/if}
                  </td>
                  <td class="kanan" class:lebih={b.status === "lewat" || b.status === "kurang"}>
                    {#if b.sisa_akhir !== null}{formatRp(b.sisa_akhir)}<br />{/if}<span class="kecil" class:lebih={b.status === "lewat" || b.status === "kurang"}>{keterangan(b)}</span>
                  </td>
                </tr>
                {#if bukaBulan === kunci(b)}
                  {@const tercatat = b.bulan.reduce<number>((n, x) => n + (x ?? 0), 0)}
                  <tr><td colspan="6" class="anak">
                    <div class="per-bulan">
                      {#each b.bulan as n, i}<div><span class="kecil">{namaBulan(i + 1)}</span><br />{n === null ? "-" : formatRp(n)}</div>{/each}
                    </div>
                    {#if Math.abs(b.realisasi - tercatat) >= 0.5}
                      <p class="kecil">{formatRp(b.realisasi - tercatat)} belum terbagi per bulan, karena laporan bulan sebelumnya belum diunggah atau ada koreksi.</p>
                    {/if}
                  </td></tr>
                {/if}
              {/each}
            {/if}
          </tbody>
        {/each}
      </table>
    </div>
  {/if}
{/if}

<style>
  .kepala { display: flex; justify-content: space-between; align-items: flex-start; gap: 24px; }
  .aksi { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .info { font-size: 13px; color: var(--text-2); }
  .jarak { margin: 12px 0; }
  .kosong { padding: 40px; text-align: center; }
  .kosong .info { max-width: 560px; margin: 0 auto; }
  .kosong .btn { margin-top: 12px; }
  .angka { display: flex; flex-wrap: wrap; gap: 16px 40px; padding: 14px 16px; margin-bottom: 12px; font-variant-numeric: tabular-nums; }
  .angka span, .angka label { display: block; font-size: 12px; color: var(--text-2); }
  .angka .sebaris { display: inline; }
  .angka b { font-size: 15px; }
  .angka a { display: block; margin-top: 2px; color: var(--accent); }
  .angka label { margin-left: auto; }
  .angka select { width: auto; max-width: 260px; }
  .cara { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .cari { width: 260px; margin-left: auto; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .daftar { padding: 0; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); }
  tbody:last-child tr:last-child td { border-bottom: none; }
  .sub td { background: var(--surface-2); font-weight: 600; }
  .sub .kecil, .sub .kode { font-weight: 400; }
  .anak { padding-left: 34px; }
  .lipat { display: flex; gap: 8px; padding: 0; border: none; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .panah { flex-shrink: 0; width: 12px; color: var(--text-2); }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .kecil { font-size: 12px; color: var(--text-2); }
  .blok { display: block; margin-top: 3px; text-align: right; }
  .lebih, .angka .lebih { color: var(--danger); }
  .isi { width: 170px; }
  /* Placeholder di sini perkiraan otomatis, jadi harus terbaca */
  .isi :global(input::placeholder) { color: var(--text-2); opacity: 1; }
  .per-bulan { display: grid; grid-template-columns: repeat(6, 1fr); gap: 10px 16px; font-variant-numeric: tabular-nums; }
  .per-bulan + p { margin-top: 10px; }
</style>
