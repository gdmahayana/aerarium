<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tanya } from "$lib/stores/confirm";
  import { page } from "$app/stores";
  import { formatRp } from "$lib/format";
  import { tulisAngka } from "$lib/angka";
  import { muatPilihanSumber, type PilihanSumber } from "$lib/sumber";
  import {
    cocokkanSipd, isianWaktu, kecilItem, tulisSelisih as selisih, tulisWaktu,
    type HasilSipd as Hasil, type ItemSipd as Item, type SisiSipd as Sisi, type StatusSipd as Status, type SubSipd as Sub,
  } from "$lib/sipd";
  import AmbilSipd, { type HasilAmbil } from "$lib/components/AmbilSipd.svelte";
  import AnggapSama from "$lib/components/AnggapSama.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";

  interface Berkas {
    path: string; entri: string | null; nama: string; diubah: number | null;
    kode: string; uraian: string; total: number; jumlah_item: number; pagu_beda: number | null;
    tersimpan: string | null; galat: string | null;
  }

  let loading = $state(true);
  let memuat = $state(false);
  let tahun = $state(0);
  let anggaranId = $state<number | null>(null);
  let pilihan = $state<PilihanSumber[]>([]);
  let kunciRencana = $state("sekarang");
  /** Kondisi yang dianggap sama dengan SIPD untuk sub kegiatan tanpa ekspor. Kosong = tidak ada. */
  let kunciDasar = $state("");
  let hasil = $state<Hasil | null>(null);
  let terbuka = $state<Set<string>>(new Set());
  let saring = $state<"perlu" | Status | "diketik" | "dianggap" | "tanpa_data">("perlu");

  /** Satu berkas pilihan: sebuah Excel, atau ZIP berisi banyak. Waktunya satu untuk seisi berkas. */
  interface Pilihan { path: string; nama: string; zip: boolean; waktu: string; isi: Berkas[] }
  let berkas = $state<Pilihan[] | null>(null);
  let memeriksa = $state(false);
  let menyimpan = $state(false);

  let batasan = $state("");
  let rincianSipd = $state("");

  onMount(async () => {
    try {
      const data = await muatPilihanSumber();
      if (!data) return;
      ({ tahun, pilihan, anggaranId } = data);
      const minta = (nama: string) => pilihan.find(p => p.kunci === $page.url.searchParams.get(nama))?.kunci;
      kunciRencana = minta("rencana") ?? "sekarang";
      kunciDasar = minta("dasar") ?? "";
      await cocokkan();
      bukaYangPerlu();
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  });

  async function cocokkan() {
    memuat = true;
    try {
      hasil = await cocokkanSipd(pilihan, kunciRencana, kunciDasar);
    } catch (e) {
      hasil = null;
      toast.error(String(e));
    } finally {
      memuat = false;
    }
  }

  /** Bila yang perlu dikerjakan sedikit, itemnya langsung terlihat */
  function bukaYangPerlu() {
    terbuka = new Set(semuaItem.filter(perlu).length <= 40 ? berdata.filter(s => s.item.some(perlu)).map(s => s.kode) : []);
  }

  // ─── Unggah
  async function pilihBerkas() {
    memeriksa = true;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const paths = await open({ multiple: true, filters: [{ name: "Excel atau ZIP SIPD", extensions: ["xlsx", "zip"] }] });
      if (!paths?.length) return;
      const periksa = await invoke<Berkas[]>("periksa_ekspor_sipd", { anggaranId, paths });
      const grup: Pilihan[] = [];
      for (const b of periksa) {
        let g = grup.find(g => g.path === b.path);
        if (!g) {
          g = {
            path: b.path, nama: b.path.split(/[\\/]/).at(-1)!, zip: b.entri !== null,
            waktu: b.diubah === null ? "" : isianWaktu(b.diubah), isi: [],
          };
          grup.push(g);
        }
        g.isi.push(b);
      }
      // Di ZIP, program penunjang bernama X.XX sehingga urutannya paling belakang
      for (const g of grup) g.isi.sort((a, b) => a.kode.localeCompare(b.kode));
      berkas = grup;
    } catch (e) {
      toast.error(String(e), 10000);
    } finally {
      memeriksa = false;
    }
  }

  const baik = (g: Pilihan) => g.isi.filter(b => !b.galat);
  const ditolak = (g: Pilihan) => g.isi.filter(b => b.galat);
  const lebihLama = (g: Pilihan, b: Berkas) => !!b.tersimpan && !!g.waktu && g.waktu < b.tersimpan;
  let berkasBaik = $derived((berkas ?? []).flatMap(g => baik(g).map(b => ({ ...b, waktu: g.waktu }))));

  async function simpan() {
    menyimpan = true;
    try {
      const n = await invoke<number>("simpan_ekspor_sipd", {
        anggaranId, berkas: berkasBaik.map(b => ({ path: b.path, entri: b.entri, waktu_ekspor: b.waktu })),
      });
      const kode = berkasBaik.map(b => b.kode);
      berkas = null;
      await cocokkan();
      // Langsung tunjukkan sub kegiatan yang baru diunggah
      baruDiunggah = kode.length <= 3 ? (hasil?.sub_kegiatan ?? []).filter(s => kode.some(k => samaKode(k, s.kode))).map(s => s.kode) : [];
      bukaYangPerlu();
      for (const k of baruDiunggah) terbuka = new Set([...terbuka, k]);
      toast.success(`${n} ekspor SIPD tersimpan`);
    } catch (e) {
      toast.error(String(e), 10000);
    } finally {
      menyimpan = false;
    }
  }

  const samaKode = (a: string, b: string) => {
    const k = (s: string) => s.split(".").map(Number).join(".");
    return k(a) === k(b);
  };

  async function hapus(s: Sub) {
    if (!s.unggahan) return;
    const sisa = s.unggahan.lebih_lama ? " Ekspor sebelumnya akan dipakai lagi." : "";
    if (!(await tanya(`Hapus ekspor SIPD ${s.kode} dari ${tulisWaktu(s.unggahan.waktu_ekspor)}? Rencana tidak berubah.${sisa}`))) return;
    try {
      await invoke("hapus_ekspor_sipd", { id: s.unggahan.id });
      await cocokkan();
      toast.success("Ekspor SIPD dihapus");
    } catch (e) {
      toast.error(String(e));
    }
  }

  // ─── Ambil isi SIPD ke rencana
  let diambil = $state<Sub | null>(null);
  /** Hasil pengambilan terakhir, dengan tautan ke perbandingan sebelum dan sesudahnya */
  let hasilAmbil = $state<(HasilAmbil & { kode: string }) | null>(null);

  async function setelahAmbil(h: HasilAmbil) {
    hasilAmbil = { ...h, kode: diambil!.kode };
    diambil = null;
    baruDiunggah = [];
    await cocokkan();
    // Rekam yang baru ikut masuk ke daftar pilihan
    try {
      pilihan = (await muatPilihanSumber())?.pilihan ?? pilihan;
    } catch (e) {
      toast.error(String(e));
    }
  }

  // ─── Tampilan
  const STATUS: Record<Status, { label: string; warna: string }> = {
    belum_diinput: { label: "Belum diinput", warna: "var(--danger)" },
    berbeda: { label: "Berbeda", warna: "var(--warning)" },
    hanya_sipd: { label: "Hanya di SIPD", warna: "var(--accent)" },
    selesai: { label: "Selesai", warna: "var(--success)" },
  };

  let semua = $derived(hasil?.sub_kegiatan ?? []);
  let berdata = $derived(semua.filter(s => s.total_sipd !== null));
  let tanpaData = $derived(semua.filter(s => s.total_sipd === null));
  let semuaItem = $derived(berdata.flatMap(s => s.item));
  const perlu = (i: Item) => i.status !== "selesai" && !i.diketik;
  let semuaKecil = $derived(semuaItem.filter(perlu).flatMap(kecilItem));
  const hitung = (item: Item[], st: Status) => item.filter(i => i.status === st && !i.diketik).length;
  const alamat = $derived(`rencana=${kunciRencana}&dasar=${kunciDasar}`);

  let cip = $derived([
    { kunci: "perlu" as const, label: "Perlu dikerjakan", jumlah: semuaItem.filter(perlu).length },
    ...(Object.keys(STATUS) as Status[]).map(k => ({ kunci: k, label: STATUS[k].label, jumlah: hitung(semuaItem, k) })),
    { kunci: "diketik" as const, label: "Sudah diketik", jumlah: semuaItem.filter(i => i.diketik).length },
    { kunci: "dianggap" as const, label: "Dianggap sama", jumlah: semuaItem.filter(i => i.dianggap.length).length },
    { kunci: "tanpa_data" as const, label: "Sub kegiatan belum ada data", jumlah: tanpaData.length },
  ]);

  const itemTampil = (s: Sub) =>
    s.item.filter(i => saring === "perlu" ? perlu(i) : saring === "diketik" ? i.diketik : saring === "dianggap" ? i.dianggap.length > 0 : i.status === saring && !i.diketik);
  /** Tetap tampil setelah diunggah, walaupun ternyata sudah sama */
  let baruDiunggah = $state<string[]>([]);
  let sudahSama = $derived(berdata.filter(s => !s.item.some(perlu)).length);
  let perluInput = $derived(semuaItem.some(i => i.status !== "selesai" || i.terlihat) || berdata.some(s => s.terhapus.length));
  let subTampil = $derived(
    saring === "tanpa_data" ? tanpaData : saring === "perlu" ? berdata.filter(s => s.item.some(perlu) || baruDiunggah.includes(s.kode)) : berdata.filter(s => itemTampil(s).length > 0),
  );

  /** Item berurutan yang rekeningnya sama ditulis di bawah satu judul. */
  function perRekening(item: Item[]) {
    const grup: { kode: string; uraian: string; item: Item[] }[] = [];
    for (const i of item) {
      if (grup.at(-1)?.kode !== i.kode_rekening) grup.push({ kode: i.kode_rekening, uraian: i.uraian_rekening, item: [] });
      grup.at(-1)!.item.push(i);
    }
    return grup;
  }

  function ringkas(s: Sub) {
    const bagian = (["belum_diinput", "berbeda", "hanya_sipd"] as Status[])
      .map(k => [hitung(s.item, k), STATUS[k].label.replace(/^./, h => h.toLowerCase())] as const)
      .filter(([n]) => n);
    const diketik = s.item.filter(i => i.diketik).length;
    if (diketik) bagian.push([diketik, "sudah diketik"]);
    const dianggap = s.item.filter(i => i.dianggap.length).length;
    if (dianggap) bagian.push([dianggap, "dianggap sama"]);
    return bagian.length ? bagian.map(([n, l]) => `${n} ${l}`).join(", ") : `semua ${s.item.length} item selesai`;
  }

  function toggle(kode: string) {
    const s = new Set(terbuka);
    s.has(kode) ? s.delete(kode) : s.add(kode);
    terbuka = s;
  }

  // ─── Cek cepat
  let cek = $derived.by(() => {
    if (!hasil) return [];
    const rencana = hasil.total_rencana;
    const baris: { teks: string; nilai: string; perlu: boolean }[] = [];
    const tambah = (teks: string, n: number) => baris.push({ teks, nilai: selisih(n), perlu: Math.abs(n) >= 0.5 });
    if (batasan && rincianSipd) tambah("Sisa batasan pagu yang belum dirinci di SIPD", Number(batasan) - Number(rincianSipd));
    if (batasan) tambah("Rencana dibanding batasan pagu", rencana - Number(batasan));
    if (rincianSipd) {
      const beda = rencana - Number(rincianSipd);
      tambah("Rencana dibanding total rincian di SIPD", beda);
      if (berdata.some(s => s.unggahan) && Math.abs(beda) >= 0.5) {
        const terunggah = berdata.filter(s => s.unggahan).reduce((n, s) => n + s.total_rencana - (s.total_sipd ?? 0), 0);
        tambah("  dari sub kegiatan yang sudah diunggah", terunggah);
        tambah("  dari sub kegiatan yang belum diunggah", beda - terunggah);
      }
    }
    return baris;
  });
</script>

{#snippet nilai(s: Sisi | null)}
  {#if s}
    <div class="total">{formatRp(s.total)}</div>
    <div class="kecil">{s.koefisien} × {tulisAngka(s.harga)}{s.ppn ? ` + PPN ${tulisAngka(s.ppn)}%` : ""}</div>
  {:else}
    <div class="kecil">tidak ada</div>
  {/if}
{/snippet}

<div class="page-header kepala">
  <h2>Cocokkan dengan SIPD</h2>
  {#if anggaranId !== null}
    <label>Rencana
      <select class="input" bind:value={kunciRencana} onchange={cocokkan} disabled={memuat}>
        {#each pilihan as p (p.kunci)}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </label>
    {#if perluInput}<a class="btn btn-ghost" href="/anggaran/bandingkan/sipd/input?{alamat}">Buka lembar input</a>{/if}
    <button class="btn btn-primary" onclick={pilihBerkas} disabled={memeriksa}>{memeriksa ? "Memeriksa..." : "Unggah ekspor SIPD"}</button>
  {/if}
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if anggaranId === null}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  {#if hasil}
    {#if kunciDasar || tanpaData.length}
      <label class="dasar">Isi SIPD bila ekspornya belum diunggah
        <select class="input" bind:value={kunciDasar} onchange={cocokkan} disabled={memuat}>
          <option value="">Belum diketahui</option>
          {#each pilihan.filter(p => p.kunci !== kunciRencana) as p (p.kunci)}<option value={p.kunci}>Sama dengan {p.label}</option>{/each}
        </select>
      </label>
    {/if}

    {#if hasilAmbil}
      <div class="card hasil-ambil" role="status">
        <div>
          <strong>Isi SIPD {hasilAmbil.kode} sudah masuk ke rencana.</strong>
          {[[hasilAmbil.diubah, "diubah"], [hasilAmbil.ditambah, "ditambah"], [hasilAmbil.dihapus, "dihapus"]].filter(([n]) => n).map(([n, l]) => `${n} item ${l}`).join(", ")}.
          <div class="kecil">
            Total rincian sekarang {formatRp(hasilAmbil.total)}.
            {#if Math.abs(hasilAmbil.pagu - hasilAmbil.total) >= 1}Pagu tetap {formatRp(hasilAmbil.pagu)}, {hasilAmbil.pagu > hasilAmbil.total ? "tersisa" : "kurang"} {formatRp(Math.abs(hasilAmbil.pagu - hasilAmbil.total))}.{/if}
          </div>
        </div>
        <a class="btn btn-ghost" href="/anggaran/bandingkan?a={hasilAmbil.sebelum}&b={hasilAmbil.sesudah}">Lihat yang berubah</a>
      </div>
    {/if}

    {#if berdata.length === 0}
      <div class="card" style="padding:40px; text-align:center; font-size:13px; color:var(--text-2);">
        <p style="margin-bottom:4px;">Belum ada ekspor SIPD untuk tahun {tahun}.</p>
        <p>Di SIPD, buka Sub Kegiatan Belanja, pilih Cetak RKA lalu Semua RKA Rincian Excel (ZIP), dan unggah ZIP-nya di sini tanpa diekstrak. Excel per sub kegiatan juga bisa.</p>
        {#if pilihan.length > 1}<p>Atau pilih rekam yang isinya sama dengan SIPD sekarang di isian "Isi SIPD bila ekspornya belum diunggah".</p>{/if}
      </div>
    {:else}
      <div class="saringan">
        {#each cip.filter(c => c.jumlah || c.kunci === "perlu" || c.kunci === saring) as c (c.kunci)}
          <button class="cip" class:aktif={saring === c.kunci} aria-pressed={saring === c.kunci}
            disabled={c.jumlah === 0 && saring !== c.kunci} onclick={() => saring = c.kunci}>{c.label} <span>{c.jumlah}</span></button>
        {/each}
      </div>

      {#if saring === "tanpa_data"}
        <p class="kecil" style="margin-bottom:8px;">Ekspornya belum diunggah, jadi belum diketahui sama atau tidak dengan SIPD.</p>
      {/if}

      {#if subTampil.length}
      <div class="card daftar">
        <div class="kepala-sub judul">
          <span></span><span class="angka">Di SIPD</span><span class="angka">Rencana</span><span class="angka">Selisih</span>
        </div>
        {#each subTampil as s, i (s.kode)}
          {@const buka = terbuka.has(s.kode)}
          <KepalaKegiatan kode={s.kode} sebelum={subTampil[i - 1]?.kode} />
          <div class="sub">
            <div class="kepala-sub">
              <button class="buka" onclick={() => toggle(s.kode)} aria-expanded={buka} disabled={s.total_sipd === null}>
                <span class="panah">{s.total_sipd !== null ? (buka ? "▾" : "▸") : ""}</span>
                <span style="min-width:0;" title={s.unggahan ? `Menurut ekspor ${tulisWaktu(s.unggahan.waktu_ekspor)}` : undefined}>
                  <span class="nama">{s.uraian}</span>
                  <span class="kecil">{s.kode} · {#if s.total_sipd === null}belum ada data SIPD{:else}{ringkas(s)}{s.unggahan ? (s.di_rencana ? "" : ", tidak ada di rencana") : ", tanpa ekspor"}{/if}</span>
                </span>
              </button>
              <div class="angka">{s.total_sipd === null ? "—" : formatRp(s.total_sipd)}</div>
              <div class="angka">{formatRp(s.total_rencana)}</div>
              <div class="angka">{s.total_sipd === null ? "—" : selisih(s.total_rencana - s.total_sipd)}</div>
            </div>
            {#if buka && s.total_sipd !== null}
              {#each perRekening(itemTampil(s)) as g}
                <div class="rekening">{g.kode} — {g.uraian}</div>
                {#each g.item as i}
                  <div class="item">
                    <div style="min-width:0;">
                      <div class="uraian" title="# {i.kelompok} › {i.keterangan}{i.sumber_dana ? ` · ${i.sumber_dana}` : ''}">{i.uraian}{#if i.spesifikasi && i.spesifikasi !== "-"}<span class="kecil"> ({i.spesifikasi})</span>{/if}</div>
                      {#each i.beda as b}
                        <div class="beda">{b.isian}: di SIPD {b.sipd}, rencana <strong>{b.rencana}</strong></div>
                      {/each}
                      {#if perlu(i)}<AnggapSama {anggaranId} kecil={kecilItem(i)} semua={semuaKecil} onubah={cocokkan} />{/if}
                      {#if i.dianggap.length}
                        {#each i.dianggap as k}<div class="kecil">Dianggap sama. {k.teks}</div>{/each}
                        <AnggapSama {anggaranId} kecil={i.dianggap} batal onubah={cocokkan} />
                      {/if}
                      {#if i.tanda_gugur}<div class="beda">Pernah ditandai sudah diketik, tetapi ekspor ini belum menunjukkannya.</div>{/if}
                      {#if i.dugaan}<div class="kecil">Dipasangkan karena mirip. Periksa apakah memang item yang sama.</div>{/if}
                    </div>
                    <div class="angka">{@render nilai(i.sipd)}</div>
                    <div class="angka">{@render nilai(i.rencana)}</div>
                    <div class="status" style="color:{i.diketik ? 'var(--text-3)' : STATUS[i.status].warna};">{i.diketik ? "Sudah diketik" : STATUS[i.status].label}{#if i.diketik && s.unggahan}<div class="kecil">belum terlihat di ekspor</div>{/if}</div>
                  </div>
                {/each}
              {:else}
                <div class="kosong">{s.item.every(i => i.status === "selesai") ? "Semua item di sub kegiatan ini sudah sama dengan SIPD." : "Tidak ada yang perlu dikerjakan di sini. Unggah ekspor baru untuk memastikannya."}</div>
              {/each}
              {#if s.unggahan}
                <div class="kaki">
                  <span class="kecil">{s.unggahan.nama_berkas}</span>
                  {#if kunciRencana === "sekarang" && s.di_rencana && s.item.some(perlu)}
                    <button class="btn btn-ghost" style="order:1; margin-left:auto;" onclick={() => diambil = s}>Ambil dari SIPD ke rencana</button>
                  {/if}
                  <button class="hapus-ekspor" onclick={() => hapus(s)}>Hapus ekspor ini</button>
                </div>
              {/if}
            {/if}
          </div>
        {/each}
      </div>
      {/if}
      {#if saring === "perlu" && sudahSama}
        <p class="kecil" style="margin-top:12px;">
          {#if !subTampil.length}<strong style="color:var(--success);">Semua sudah sama dengan SIPD.</strong>{/if}
          {sudahSama} sub kegiatan tidak ada yang perlu dikerjakan. Pilih Selesai untuk melihat itemnya.
        </p>
      {/if}
    {/if}

    <details class="cek-cepat" open={berdata.length === 0}>
      <summary>Cek cepat dengan dua angka dari SIPD</summary>
      <div class="kecil" style="margin:8px 0 10px;">Salin dua angka dari halaman SIPD. Total rencana: <strong>{formatRp(hasil.total_rencana)}</strong>.</div>
      <div style="display:flex; gap:12px; flex-wrap:wrap;">
        <div style="flex:0 1 240px;">
          <label for="cek-batasan" class="label" style="display:block; margin-bottom:4px;">Batasan pagu di SIPD</label>
          <InputRupiah id="cek-batasan" bind:value={batasan} placeholder="0" />
        </div>
        <div style="flex:0 1 240px;">
          <label for="cek-rincian" class="label" style="display:block; margin-bottom:4px;">Total rincian di SIPD</label>
          <InputRupiah id="cek-rincian" bind:value={rincianSipd} placeholder="0" />
        </div>
      </div>
      {#if cek.length}
        <dl class="cek">
          {#each cek as c}
            <dt class:anak={c.teks.startsWith(" ")}>{c.teks.trim()}</dt>
            <dd style="color:{c.perlu ? 'var(--warning)' : 'var(--success)'};">{c.nilai}</dd>
          {/each}
        </dl>
      {/if}
    </details>
  {/if}
{/if}

{#if diambil && anggaranId !== null}
  <AmbilSipd {anggaranId} sub={diambil} item={diambil.item.filter(perlu)} tujuan={pilihan[0]?.label.replace("Sekarang: ", "") ?? ""}
    onclose={() => diambil = null} onselesai={setelahAmbil} />
{/if}

<Modal open={berkas !== null} judul="Unggah ekspor SIPD" lebar={720} onclose={() => berkas = null}>
  <p class="kecil" style="margin-bottom:12px;">
    Rencana tidak berubah sampai isinya Anda ambil sendiri. Waktu ekspor diisi dari waktu berkas; ubah bila tidak tepat, karena yang dipakai adalah ekspor terbaru.
  </p>
  <div style="display:flex; flex-direction:column; gap:8px; margin-bottom:16px;">
    {#each berkas ?? [] as g (g.path)}
      {@const terbaca = baik(g)}
      {@const bedaPagu = terbaca.filter(b => b.pagu_beda !== null)}
      {@const lama = terbaca.filter(b => lebihLama(g, b)).length}
      <div class="card" style="padding:12px 14px; {terbaca.length ? '' : 'border-color:var(--danger);'}">
        <div style="display:flex; gap:16px; align-items:flex-start;">
          <div style="flex:1; min-width:0;">
            {#if g.zip && terbaca.length}
              <div class="uraian">{g.nama}</div>
              <div class="kecil">
                {terbaca.length} sub kegiatan, {terbaca.reduce((n, b) => n + b.jumlah_item, 0)} item, {formatRp(terbaca.reduce((n, b) => n + b.total, 0))}. Subtotal di berkas cocok.
              </div>
              {#if lama}<div class="beda">{lama} sub kegiatan sudah punya ekspor yang lebih baru, jadi yang ini tidak akan dipakai.</div>{/if}
            {:else if terbaca.length}
              <div class="kode">{terbaca[0].kode}</div>
              <div class="uraian">{terbaca[0].uraian}</div>
              <div class="kecil">{terbaca[0].jumlah_item} item, {formatRp(terbaca[0].total)}. Subtotal di berkas cocok.</div>
              {#if lama}<div class="beda">Lebih lama dari ekspor yang sudah ada ({tulisWaktu(terbaca[0].tersimpan!)}), jadi tidak akan dipakai.</div>{/if}
            {:else}
              <div class="uraian">{g.nama}</div>
            {/if}
          </div>
          {#if terbaca.length}
            <label style="flex:0 0 210px;">
              <span class="label" style="display:block; margin-bottom:4px;">Waktu ekspor</span>
              <input class="input" type="datetime-local" bind:value={g.waktu} />
              {#if g.waktu}<span class="kecil">{tulisWaktu(g.waktu)}</span>{/if}
            </label>
          {/if}
        </div>
        {#if bedaPagu.length}
          <div class="beda" style="margin-top:8px;">
            Pagu Validasi {g.zip ? `${bedaPagu.length} sub kegiatan` : "sub kegiatan ini"} belum sama dengan Total Rincian di SIPD. Semua itemnya terbaca dan tetap disimpan.
          </div>
          {#each bedaPagu as b (b.entri)}
            {@const selisih = b.total - b.pagu_beda!}
            <div class="isi-zip">
              <span><span class="kode">{b.kode}</span> {b.uraian}</span>
              <span class="angka">
                {selisih > 0 ? "Lebih" : "Sisa"} {formatRp(Math.abs(selisih))}
                <span class="kecil" style="display:block;">Pagu Validasi {formatRp(b.pagu_beda!)}</span>
                <span class="kecil" style="display:block;">Total Rincian {formatRp(b.total)}</span>
              </span>
            </div>
          {/each}
        {/if}
        {#if g.zip && ditolak(g).length}
          <div class="tolak" style="margin-top:8px; font-weight:600;">{ditolak(g).length} berkas di ZIP ini tidak disimpan:</div>
        {/if}
        {#each ditolak(g) as b}
          <div class="tolak">{g.zip ? `${b.nama}: ` : "Tidak disimpan. "}{b.galat}</div>
        {/each}
        {#if g.zip && terbaca.length}
          <details>
            <summary class="kecil">Lihat sub kegiatannya</summary>
            {#each terbaca as b (b.entri)}
              <div class="isi-zip">
                <span><span class="kode">{b.kode}</span> {b.uraian}</span>
                <span class="angka">{formatRp(b.total)}</span>
              </div>
            {/each}
          </details>
        {/if}
      </div>
    {/each}
  </div>
  <div style="display:flex; justify-content:flex-end; gap:8px;">
    <button class="btn btn-ghost" onclick={() => berkas = null}>Batal</button>
    <button class="btn btn-primary" onclick={simpan} disabled={menyimpan || berkasBaik.length === 0 || berkasBaik.some(b => !b.waktu)}>
      Simpan {berkasBaik.length} ekspor
    </button>
  </div>
</Modal>

<style>
  .kecil { font-size:12px; font-weight: 400; color: var(--text-3); }
  .cek { display: grid; grid-template-columns: max-content max-content; gap: 4px 24px; margin-top: 12px; font-size: 12px; }
  .cek dt { color: var(--text-2); }
  .cek dt.anak { padding-left: 16px; }
  .cek dd { text-align: right; font-weight: 600; font-variant-numeric: tabular-nums; }
  .saringan { display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 12px; }
  .cip {
    background: var(--surface); color: var(--text-2); border: 1px solid var(--border); border-radius: 999px;
    padding: 5px 12px; font: inherit; font-size: 12px; cursor: pointer;
  }
  .cip span { color: var(--text-3); font-variant-numeric: tabular-nums; }
  .cip.aktif { background: var(--accent); border-color: var(--accent); color: var(--on-accent); font-weight: 600; }
  .cip.aktif span { color: inherit; }
  .cip:disabled { opacity: 0.5; cursor: default; }
  .kepala { display: flex; align-items: flex-end; gap: 10px; }
  .kepala h2 { flex: 1; }
  .kepala label { width: 300px; font-size: 12px; color: var(--text-2); }
  .dasar { display: block; max-width: 420px; margin-bottom: 14px; font-size: 12px; color: var(--text-2); }
  .cek-cepat { margin-top: 20px; font-size: 13px; color: var(--text-2); }
  .daftar { overflow: hidden; }
  .sub + .sub { border-top: 1px solid var(--border); }
  .kepala-sub.judul { padding: 8px 14px; background: var(--surface-2); font-size: 12px; font-weight: 600; color: var(--text-2); }
  .kepala-sub, .item { display: grid; align-items: start; gap: 12px; padding: 10px 14px; }
  .kepala-sub { grid-template-columns: minmax(0, 1fr) 130px 130px 130px; font-size: 13px; font-weight: 600; }
  .item { grid-template-columns: minmax(0, 1fr) 170px 170px 96px; font-size: 12px; padding: 6px 14px 6px 34px; }
  .buka {
    display: flex; gap: 6px; text-align: left; background: none; border: none; padding: 0; min-width: 0;
    font: inherit; color: var(--text); cursor: pointer;
  }
  .buka:disabled { cursor: default; }
  .panah { flex: 0 0 14px; color: var(--text-3); font-size:12px; line-height: 20px; }
  .kode { font-size: 12px; font-weight: 400; font-family: monospace; color: var(--text-3); }
  .nama { display: block; }
  .angka { text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .total { font-weight: 600; }
  .status { text-align: right; font-size:12px; font-weight: 700; }
  .rekening { padding: 10px 14px 2px 34px; font-size:12px; font-weight: 600; color: var(--text-2); }
  .uraian { font-size: 12px; font-weight: 600; color: var(--text); overflow-wrap: anywhere; }
  .beda { font-size:12px; color: var(--warning); }
  .tolak { font-size: 12px; color: var(--danger); overflow-wrap: anywhere; }
  details { margin-top: 8px; }
  summary { cursor: pointer; }
  .isi-zip { display: flex; justify-content: space-between; gap: 16px; padding: 4px 0; font-size: 12px; }
  .isi-zip .angka { flex: 0 0 auto; }
  .kosong { padding: 16px 34px; border-top: 1px solid var(--border); font-size: 12px; color: var(--text-2); }
  .hasil-ambil { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 16px; margin-bottom: 12px; font-size: 13px; color: var(--text); }
  .hasil-ambil .btn { flex: 0 0 auto; }
  .kaki { display: flex; align-items: center; gap: 12px; padding: 2px 14px 10px 34px; }
  .hapus-ekspor { padding: 0; border: 0; background: none; color: var(--text-3); font: inherit; font-size: 12px; text-decoration: underline; cursor: pointer; }
  .hapus-ekspor:hover { color: var(--danger); }
</style>
