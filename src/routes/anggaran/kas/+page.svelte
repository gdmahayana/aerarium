<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";
  import { tulisAngka } from "$lib/angka";
  import { bacaIsian, PILIHAN_BULAN, rencanaKas } from "$lib/gaji";
  import { batasKas, bergeser, jumlah, kasKosong, selisihKas, sisaItem, type AnggaranKas, type BarisKas, type ItemKas } from "$lib/kas";
  import BandingKas from "$lib/components/BandingKas.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import Modal from "$lib/components/Modal.svelte";

  const TRIWULAN = ["Triwulan I", "Triwulan II", "Triwulan III", "Triwulan IV"];
  const POLA = [
    { nama: "Setiap bulan", bulan: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] },
    { nama: "Akhir triwulan", bulan: [3, 6, 9, 12] },
    { nama: "Tengah dan akhir tahun", bulan: [6, 12] },
  ];

  let memuat = $state(true);
  let anggaranId = $state<number | null>(null);
  let kas = $state<AnggaranKas | null>(null);
  /** Id sub kegiatan di Rincian Belanja menurut kodenya */
  let idSub = $state<Record<string, number>>({});
  let perBulan = $state(false);
  let sibuk = $state(false);

  /** Rekening yang sedang dibagi; kode null berarti semua rekening di sub kegiatan ini */
  let membagi = $state<{ kode: string | null; uraian: string } | null>(null);
  let bulanBagi = $state<number[]>([]);
  /** Rekening yang itemnya dibuka atau ditutup sendiri; bawaannya terbuka bila itemnya sedikit */
  let buka = $state<Record<string, boolean>>({});
  let menyesuaikan = $state(false);
  let mulai = $state(1);
  let mencatat = $state(false);
  let tanggal = $state("");

  /** Bisa dibuka langsung dari Realisasi Keuangan */
  let dibanding = $state($page.url.searchParams.get("lihat") === "realisasi");

  const kodeSub = $derived($page.url.searchParams.get("sub"));
  const sub = $derived(kas?.sub.find(s => s.kode === kodeSub) ?? null);
  const semua = $derived(kas?.sub.flatMap(s => s.rekening) ?? []);
  const total = $derived(perBulanDari(semua));
  const totalAnggaran = $derived(semua.reduce((n, b) => n + b.anggaran, 0));
  const kosong = $derived(semua.filter(kasKosong).length);
  const beda = $derived(semua.filter(b => !b.sesuai).length);
  const resmi = $derived(kas?.dasar.penetapan_id != null);
  /** Pembagian awal mengisi yang kosong; sesudah pernah dicatat, bedanya berasal dari pergeseran */
  const awal = $derived(kosong > 0 && !kas?.catatan.length);
  const urutan = $derived(kas?.sub.findIndex(s => s.kode === kodeSub) ?? -1);

  function perBulanDari(baris: BarisKas[]) {
    return PILIHAN_BULAN.map((_, i) => baris.reduce((n, b) => n + b.bulan[i], 0));
  }
  const perTriwulan = (bulan: number[]) => TRIWULAN.map((_, t) => jumlah(bulan.slice(t * 3, t * 3 + 3)));
  const formatTanggal = (t: string) => new Date(`${t}T00:00:00`).toLocaleDateString("id-ID", { dateStyle: "long" });

  async function muat() {
    kas = await invoke<AnggaranKas>("get_anggaran_kas", { anggaranId });
  }

  onMount(async () => {
    try {
      const tahun = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!tahun) return;
      anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: tahun.id })).id;
      const kini = new Date();
      mulai = kini.getFullYear() === tahun.tahun ? kini.getMonth() + 1 : 1;
      await muat();
      const daftar = await invoke<{ anggaran_sub_kegiatan_id: number; kode: string }[]>("get_ringkasan_sub_kegiatan", { anggaranId });
      idSub = Object.fromEntries(daftar.map(s => [s.kode, s.anggaran_sub_kegiatan_id]));
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); await muat(); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  /** Item belanja setahun diketik nilainya, item lain volumenya */
  function ketik(it: ItemKas, i: number, v: string) {
    const n = Number(v) || 0;
    it.bulan[i] = it.setahun ? n / it.harga : n;
    diketik = true;
  }

  function tampil(it: ItemKas, i: number) {
    if (!it.bulan[i]) return "";
    return String(it.setahun ? Math.round(it.bulan[i] * it.harga) : +it.bulan[i].toFixed(4));
  }

  // Peristiwa change tidak dipakai: InputRupiah menulis ulang isinya sambil diketik, dan
  // WebKitGTK bisa tidak mengirimnya setelah itu
  let diketik = false;

  /** Disimpan saat pindah kotak. Yang diperbarui hanya hitungannya, supaya kotak lain yang
      sudah mulai diketik tidak tertimpa. */
  async function simpan(b: BarisKas, it: ItemKas) {
    if (!diketik) return;
    diketik = false;
    try {
      const baru = await invoke<BarisKas>("simpan_volume_kas", { anggaranId, itemId: it.id, bulan: it.bulan });
      b.bulan = baru.bulan;
      b.sesuai = baru.sesuai;
      if (kas) kas.sudah_dicatat = false;
    } catch (e) { toast.error(String(e)); await muat().catch(() => {}); }
  }

  const terbuka = (b: BarisKas) => buka[b.kode] ?? b.item.length <= 10;

  const isiKosong = () => jalankan(async () => {
    const h = await invoke<{ rekening: { kode: string }[]; isi: Record<string, unknown> | null }>("get_hitungan_gaji", { anggaranId });
    const gaji: Record<string, number[]> = {};
    if (h.isi) {
      const isi = bacaIsian(h.isi, kas!.tahun);
      for (const r of h.rekening) {
        const bulan = rencanaKas(r.kode, isi);
        if (bulan.some(n => n > 0)) gaji[r.kode] = bulan;
      }
    }
    const dariGaji = semua.filter(b => kasKosong(b) && gaji[b.kode]).length;
    const n = await invoke<number>("isi_anggaran_kas_kosong", { anggaranId, gaji });
    toast.success(`${n} rekening terisi.${dariGaji ? ` ${dariGaji} mengikuti rencana Gaji & TPP, lainnya dibagi menurut volumenya.` : " Volumenya dibagi ke 12 bulan."}`, 7000);
  });

  function bukaBagi(b: BarisKas | null) {
    const terisi = b?.bulan.flatMap((n, i) => n ? [i + 1] : []) ?? [];
    bulanBagi = terisi.length ? terisi : [...POLA[0].bulan];
    membagi = { kode: b?.kode ?? null, uraian: b?.uraian ?? sub!.uraian };
  }

  const bagi = () => jalankan(async () => {
    await invoke("bagi_anggaran_kas", { anggaranId, kodeSub, kodeRekening: membagi!.kode, bulan: bulanBagi });
    membagi = null;
  });

  const sesuaikan = () => jalankan(async () => {
    const n = await invoke<number>("sesuaikan_anggaran_kas", { anggaranId, mulai });
    menyesuaikan = false;
    toast.success(`${n} rekening disesuaikan mulai ${PILIHAN_BULAN[mulai - 1].nama}`);
  });

  const catat = () => jalankan(async () => {
    await invoke("catat_anggaran_kas", { anggaranId, tanggal });
    mencatat = false;
    toast.success(`Anggaran kas untuk ${kas!.dasar.nama} dicatat`);
  });

  async function ekspor() {
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const outputPath = await save({ filters: [{ name: "Excel", extensions: ["xlsx"] }], defaultPath: `Anggaran Kas ${kas!.tahun}.xlsx` });
      if (!outputPath) return;
      await invoke("export_anggaran_kas", { anggaranId, outputPath });
      toast.success("Anggaran kas tersimpan ke Excel");
    } catch (e) { toast.error(String(e)); }
  }

  const alihBulan = (n: number) => bulanBagi = bulanBagi.includes(n) ? bulanBagi.filter(b => b !== n) : [...bulanBagi, n];
</script>

{#snippet sisa(n: number)}
  {#if n === 0}<span class="beres">Sesuai</span>{:else}<span class="lebih">{n > 0 ? "Belum dibagi" : "Kelebihan"}<br />{formatRp(Math.abs(n))}</span>{/if}
{/snippet}

<div class="page-header">
  {#if sub}<div><a href="/anggaran/kas" style="font-size:12px; color:var(--text-2);">← Semua sub kegiatan</a></div>{/if}
  {#if sub}<JalurKegiatan kode={sub.kode} />{/if}
  <h2>{sub ? sub.uraian : "Anggaran Kas"}</h2>
  {#if sub}<p>{sub.kode}</p>{/if}
</div>

{#if memuat}
  <p class="info">Memuat...</p>
{:else if anggaranId === null}
  <div class="card tengah"><p class="info">Belum ada tahun anggaran aktif.</p><a class="btn btn-primary" href="/tahun-anggaran">Buat tahun anggaran</a></div>
{:else if !kas}
  <p class="info">Anggaran kas tidak bisa dimuat.</p>
{:else if !semua.length}
  <div class="card tengah"><p class="info">Belum ada rincian belanja yang bisa dibagi per bulan.</p><a class="btn btn-primary" href="/anggaran/sub">Susun rincian belanja</a></div>
{:else if sub}
  {@const totalSub = perBulanDari(sub.rekening)}
  <div class="alat">
    <button class="btn btn-primary" disabled={sibuk} onclick={() => bukaBagi(null)}>Bagi semua rekening</button>
    <span class="info">Atau ketik volume tiap item di bulannya. Tersimpan otomatis.</span>
    <span class="kanan-alat">
      {#if idSub[sub.kode]}<a class="btn btn-ghost" href="/anggaran/sub/{idSub[sub.kode]}">Buka rincian belanja</a>{/if}
      <button class="btn btn-ghost" disabled={urutan <= 0} onclick={() => goto(`?sub=${kas!.sub[urutan - 1].kode}`)}>Sebelumnya</button>
      <button class="btn btn-ghost" disabled={urutan >= kas.sub.length - 1} onclick={() => goto(`?sub=${kas!.sub[urutan + 1].kode}`)}>Berikutnya</button>
    </span>
  </div>
  {#key sub.kode}
    <div class="card gulir">
      <table class="matriks">
        <thead><tr><th class="tetap">Rekening dan item</th><th class="kanan">Anggaran</th><th>Sisa</th>{#each PILIHAN_BULAN as b}<th class="kanan">{b.nama}</th>{/each}</tr></thead>
        <tbody>
          {#each sub.rekening as b (b.kode)}
            <tr class="rekening">
              <td class="tetap">
                {b.uraian}<br /><span class="kode">{b.kode}</span>
                <span class="aksi-baris">
                  <button class="tautan" disabled={sibuk} onclick={() => bukaBagi(b)}>Bagi per bulan</button>
                  {#if b.item.length}<button class="tautan" aria-expanded={terbuka(b)} onclick={() => buka[b.kode] = !terbuka(b)}>{terbuka(b) ? "Tutup" : "Buka"} {b.item.length} item</button>{/if}
                </span>
              </td>
              <td class="kanan">{formatRp(b.anggaran)}</td>
              <td class="sisa">{#if selisihKas(b) === 0 && !b.sesuai}<span class="lebih">Volume belum pas</span>{:else}{@render sisa(selisihKas(b))}{/if}</td>
              {#each b.bulan as n, i}
                <td class="kanan">{n ? formatRp(n) : "-"}{#if b.semula && b.semula[i] !== n}<span class="semula">semula {tulisAngka(b.semula[i])}</span>{/if}</td>
              {/each}
            </tr>
            {#if terbuka(b)}
              {#each b.item as it (it.id)}
                {@const kurang = sisaItem(it)}
                <tr>
                  <td class="tetap item">{it.uraian}{#if it.spesifikasi}<span class="kecil blok">{it.spesifikasi}</span>{/if}</td>
                  <td class="kanan">{formatRp(it.volume * it.harga)}<span class="kecil blok">{tulisAngka(it.volume)} {it.satuan} x {tulisAngka(Math.round(it.harga * 100) / 100)}</span></td>
                  <td class="sisa">
                    {#if kurang === 0}<span class="beres">Sesuai</span>
                    {:else}<span class="lebih">{kurang > 0 ? "Belum dibagi" : "Kelebihan"}<br />{it.setahun ? formatRp(Math.abs(kurang) * it.harga) : `${tulisAngka(Math.abs(kurang))} ${it.satuan}`}</span>{/if}
                  </td>
                  {#each PILIHAN_BULAN as bln, i (bln.id)}
                    <td>
                      <InputRupiah awalan="" aria-label="{it.setahun ? 'Nilai' : 'Volume'} {bln.nama} {it.uraian}" placeholder="0" onblur={() => simpan(b, it)}
                        bind:value={() => tampil(it, i), v => ketik(it, i, v)} />
                      {#if !it.setahun && it.bulan[i]}<span class="kecil nilai">{formatRp(it.bulan[i] * it.harga)}</span>{/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            {/if}
          {/each}
        </tbody>
        <tfoot>
          <tr>
            <td class="tetap">Jumlah</td>
            <td class="kanan">{formatRp(sub.rekening.reduce((n, b) => n + b.anggaran, 0))}</td>
            <td class="sisa">{@render sisa(sub.rekening.reduce((n, b) => n + selisihKas(b), 0))}</td>
            {#each totalSub as n}<td class="kanan">{formatRp(n)}</td>{/each}
          </tr>
        </tfoot>
      </table>
    </div>
  {/key}
  {#if kas.nama_semula && sub.rekening.some(bergeser)}<p class="info jarak">Angka semula diambil dari anggaran kas yang dicatat untuk {kas.nama_semula}.</p>{/if}
{:else}
  <section class="card keadaan">
    <div class="kecil">
      {#if resmi}Dihitung dari {kas.dasar.nama}{kas.dasar.tanggal ? `, disahkan ${formatTanggal(kas.dasar.tanggal)}` : ""}
      {:else}Dihitung dari anggaran utama karena belum ada DPA{/if}
    </div>
    {#if awal}
      <h3>{kosong === semua.length ? "Bagi anggaran per bulan" : `${kosong} rekening masih kosong`}</h3>
      <p>Isi otomatis menyebar volume tiap item ke 12 bulan sebagai titik awal, dan rekening gaji mengikuti rencana di Gaji & TPP bila ada. Yang sudah Anda isi tidak berubah.</p>
    {:else if beda}
      <h3>{beda} rekening belum sama dengan {kas.dasar.nama}</h3>
      <p>{kas.catatan.length ? "Pergeseran anggaran diikuti pergeseran anggaran kas. " : ""}Sesuaikan sekaligus mulai bulan tertentu, atau buka sub kegiatannya dan ubah sendiri.</p>
    {:else if kas.sudah_dicatat}
      <h3>Anggaran kas untuk {kas.dasar.nama} sudah dicatat</h3>
      <p>Kalau jadwal kegiatan berubah, ubah bulannya lalu catat lagi.</p>
    {:else if resmi}
      <h3>Semua rekening sudah terbagi</h3>
      <p>Setelah disampaikan ke Kuasa BUD, catat di sini{batasKas(kas)}.</p>
    {:else}
      <h3>Rencana kas sudah siap</h3>
      <p>Setelah DPA disahkan dan diberi tag, rencana ini dicocokkan dengan DPA dan bisa dicatat.</p>
    {/if}
    <div class="aksi">
      {#if awal}<button class="btn btn-primary" disabled={sibuk} onclick={isiKosong}>Isi otomatis yang kosong</button>
      {:else if beda}<button class="btn btn-primary" onclick={() => menyesuaikan = true}>Sesuaikan selisih</button>
      {:else if resmi && !kas.sudah_dicatat}<button class="btn btn-primary" onclick={() => { tanggal = ""; mencatat = true; }}>Catat anggaran kas</button>{/if}
      <button class="btn btn-ghost" onclick={ekspor}>Ekspor Excel</button>
      {#if awal && beda > kosong}
        <MenuTombol label="Lainnya"><button class="pilihan-menu" onclick={() => menyesuaikan = true}>Sesuaikan selisih</button></MenuTombol>
      {/if}
    </div>
  </section>

  <div class="card angka">
    <div><span>Anggaran</span><b>{formatRp(totalAnggaran)}</b></div>
    {#each perTriwulan(total) as n, t}<div><span>{TRIWULAN[t]}</span><b>{formatRp(n)}</b><span>{totalAnggaran ? Math.round((n / totalAnggaran) * 100) : 0}%</span></div>{/each}
  </div>

  <div class="alat">
    <button class="btn btn-ghost" class:dipilih={!dibanding && !perBulan} aria-pressed={!dibanding && !perBulan} onclick={() => { dibanding = false; perBulan = false; }}>Per triwulan</button>
    <button class="btn btn-ghost" class:dipilih={!dibanding && perBulan} aria-pressed={!dibanding && perBulan} onclick={() => { dibanding = false; perBulan = true; }}>Per bulan</button>
    <button class="btn btn-ghost" class:dipilih={dibanding} aria-pressed={dibanding} onclick={() => dibanding = true}>Dibanding realisasi</button>
    {#if kas.nama_semula && !dibanding}<span class="info">Baris bertanda bergeser berbeda dari anggaran kas untuk {kas.nama_semula}.</span>{/if}
  </div>
  {#if dibanding}
    <BandingKas {anggaranId} {kosong} />
  {:else}{#key perBulan}
    <div class="card gulir daftar">
      <table class="matriks" class:penuh={!perBulan}>
        <thead><tr>
          <th class="tetap">Sub kegiatan</th><th class="kanan">Anggaran</th><th>Sisa</th>
          {#each perBulan ? PILIHAN_BULAN.map(b => b.nama) : TRIWULAN as n}<th class="kanan">{n}</th>{/each}
        </tr></thead>
        <tbody>
          {#each kas.sub as s, i (s.kode)}
            {@const bulan = perBulanDari(s.rekening)}
            <KepalaKegiatan kode={s.kode} sebelum={kas.sub[i - 1]?.kode} kolom={perBulan ? 15 : 7} />
            <tr>
              <td class="tetap"><a href="?sub={s.kode}">{s.uraian}<br /><span class="kode">{s.kode}</span></a>{#if s.rekening.some(bergeser)}<br /><span class="semula kiri">bergeser</span>{/if}</td>
              <td class="kanan">{formatRp(s.rekening.reduce((n, b) => n + b.anggaran, 0))}</td>
              <td class="sisa">
                {#if s.rekening.every(b => b.sesuai)}<span class="beres">Sesuai</span>
                {:else if bulan.every(n => !n)}<span class="info">Belum dibagi</span>
                {:else}<span class="lebih">{s.rekening.filter(b => !b.sesuai).length} rekening selisih</span>{/if}
              </td>
              {#each perBulan ? bulan : perTriwulan(bulan) as n}<td class="kanan">{formatRp(n)}</td>{/each}
            </tr>
          {/each}
        </tbody>
        <tfoot><tr>
          <td class="tetap">Jumlah</td><td class="kanan">{formatRp(totalAnggaran)}</td><td></td>
          {#each perBulan ? total : perTriwulan(total) as n}<td class="kanan">{formatRp(n)}</td>{/each}
        </tr></tfoot>
      </table>
    </div>
  {/key}{/if}

  {#if kas.catatan.length}
    <h3 class="judul-catatan">Sudah dicatat</h3>
    <div class="card catatan">
      {#each kas.catatan as c (c.id)}
        <div><span>Anggaran kas untuk {c.nama}<span class="kecil blok">Disampaikan {formatTanggal(c.tanggal)}</span></span><span>{formatRp(c.total)}</span></div>
      {/each}
    </div>
  {/if}
{/if}

<Modal open={membagi !== null} judul={membagi?.kode ? "Bagi per bulan" : "Bagi semua rekening"} onclose={() => membagi = null}>
  <div class="isian">
    <p class="info">{membagi?.uraian}. Volume tiap item disebar ke bulan yang dipilih, dan isian sebelumnya diganti. Volume tidak dipecah, jadi item yang hanya satu masuk ke satu bulan. Belanja bersatuan Tahun dibagi nilainya.</p>
    <div class="alat">{#each POLA as p}<button class="btn btn-ghost" onclick={() => bulanBagi = [...p.bulan]}>{p.nama}</button>{/each}</div>
    <div class="bulan">
      {#each PILIHAN_BULAN as b}
        {@const n = Number(b.id)}
        <button class="btn btn-ghost" class:dipilih={bulanBagi.includes(n)} aria-pressed={bulanBagi.includes(n)} onclick={() => alihBulan(n)}>{b.nama}</button>
      {/each}
    </div>
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk || !bulanBagi.length} onclick={bagi}>Bagi ke {bulanBagi.length} bulan</button>
      <button class="btn btn-ghost" onclick={() => membagi = null}>Batal</button>
    </div>
  </div>
</Modal>

<Modal open={menyesuaikan} judul="Sesuaikan selisih" onclose={() => menyesuaikan = false}>
  <div class="isian">
    <p class="info">{beda} rekening disamakan dengan {kas?.dasar.nama}. Tambahan dan pengurangan dibagi menurut rencana bulan yang tersisa, sedangkan bulan sebelumnya tidak berubah.</p>
    <label>Mulai bulan
      <select class="input" bind:value={mulai}>{#each PILIHAN_BULAN as b}<option value={Number(b.id)}>{b.nama}</option>{/each}</select>
    </label>
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk} onclick={sesuaikan}>Sesuaikan</button>
      <button class="btn btn-ghost" onclick={() => menyesuaikan = false}>Batal</button>
    </div>
  </div>
</Modal>

<Modal open={mencatat} judul="Catat anggaran kas" onclose={() => mencatat = false}>
  <div class="isian">
    <p class="info">Dicatat sebagai anggaran kas untuk {kas?.dasar.nama}. Catatan ini tetap dan tidak bisa dihapus, tetapi rencananya masih bisa diubah lalu dicatat lagi.</p>
    <label>Tanggal disampaikan ke Kuasa BUD<input class="input" type="date" bind:value={tanggal} /></label>
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk || !tanggal} onclick={catat}>Catat</button>
      <button class="btn btn-ghost" onclick={() => mencatat = false}>Batal</button>
      {#if !tanggal}<span class="kecil">Tanggal belum diisi</span>{/if}
    </div>
  </div>
</Modal>

<style>
  .info { font-size: 13px; color: var(--text-2); }
  .jarak { margin-top: 12px; }
  .kecil { font-size:12px; color: var(--text-2); }
  .blok { display: block; }
  .tengah { padding: 40px; text-align: center; }
  .tengah .btn { margin-top: 12px; }
  .keadaan { padding: 16px; margin-bottom: 12px; font-size: 13px; }
  .keadaan h3 { font-size: 16px; margin: 2px 0 4px; }
  .keadaan p { color: var(--text-2); }
  .aksi { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }
  .alat { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-bottom: 12px; }
  .alat .info { margin-left: 6px; }
  .kanan-alat { display: flex; gap: 6px; margin-left: auto; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .angka { display: flex; flex-wrap: wrap; gap: 12px 36px; padding: 14px 16px; margin-bottom: 12px; font-variant-numeric: tabular-nums; }
  .angka span { display: block; font-size: 12px; color: var(--text-2); }
  .angka b { font-size: 15px; }
  .isian { display: flex; flex-direction: column; gap: 12px; }
  .isian label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-2); }
  .isian .aksi, .isian .alat { margin: 0; }
  .bulan { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
  .bulan .btn { justify-content: center; }
  .beres { color: var(--success); }
  .lebih { color: var(--danger); }
  .tautan { padding: 0; border: none; background: none; color: var(--accent); font: inherit; font-size: 12px; cursor: pointer; }
  .tautan:hover, .tetap a:hover { text-decoration: underline; }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .rekening td { background: var(--surface-2); }
  .item { padding-left: 22px; }
  .aksi-baris { display: flex; gap: 12px; }
  .nilai { display: block; margin-top: 2px; padding-right: 8px; text-align: right; font-variant-numeric: tabular-nums; }
  .semula { display: block; margin-top: 2px; font-size:12px; text-align: right; color: var(--warning); }
  .semula.kiri { display: inline; }
  .judul-catatan { font-size: 14px; margin: 20px 0 8px; }
  .catatan { padding: 0 16px; font-size: 13px; }
  .catatan > div { display: flex; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
  .catatan > div:last-child { border-bottom: none; }
  /* Tinggi dibatasi supaya judul bulan dan nama rekening tetap terlihat saat digulir */
  .gulir { padding: 0; overflow: auto; max-height: calc(100vh - 210px); min-height: 260px; }
  .daftar { min-height: 0; }
  .matriks { width: max-content; border-collapse: separate; border-spacing: 0; font-size: 13px; }
  .penuh { width: 100%; }
  th, td { padding: 6px 10px; text-align: left; vertical-align: middle; border-bottom: 1px solid var(--border); }
  th { position: sticky; top: 0; z-index: 1; font-size: 12px; font-weight: 600; color: var(--text-2); background: var(--surface-2); }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .sisa { min-width: 110px; font-size: 12px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .tetap { position: sticky; left: 0; z-index: 1; width: 260px; min-width: 260px; max-width: 260px; background: var(--surface); border-right: 1px solid var(--border); }
  .tetap a { color: inherit; text-decoration: none; }
  th.tetap { z-index: 2; background: var(--surface-2); }
  .matriks :global(.rupiah) { width: 122px; }
  .matriks :global(input) { padding: 6px 8px; font-size: 12px; }
  /* Tanpa will-change, WebKitGTK bisa tetap menampilkan jumlah lama setelah angkanya berganti */
  tfoot td { position: sticky; bottom: 0; z-index: 1; will-change: transform; font-weight: 600; background: var(--surface-2); }
  tfoot .tetap { z-index: 2; background: var(--surface-2); }
</style>
