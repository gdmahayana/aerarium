<script lang="ts">
  import KepalaKegiatan from "$lib/components/KepalaKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tanya } from "$lib/stores/confirm";
  import { formatRp } from "$lib/format";
  import Modal from "$lib/components/Modal.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import TandaiAncer from "$lib/components/TandaiAncer.svelte";
  import { jumlah, melebihi, terpakai, tulisPersen, type AncerAncer, type BarisAncer, type Belanja, type DaftarAncer, type SubAncer, type Tempelan } from "$lib/ancer";

  let anggaranId = $state<number | null>(null);
  let tahun = $state(0);
  let data = $state<DaftarAncer | null>(null);
  let loading = $state(true);
  let sibuk = $state(false);
  let dibuka = $state(new Set<number>());
  let menandai = $state<AncerAncer | null>(null);

  /** Isian satu ancer-ancer; id null berarti baru */
  let isian = $state<{ id: number | null; kelompok: string; uraian: string; pagu: string } | null>(null);
  let menempel = $state(false);
  let teks = $state("");
  let hasilTempel = $state<Tempelan | null>(null);
  /** Id master sub kegiatan yang dicentang selama dialog pilihan terbuka */
  let memilihSub = $state<Set<number> | null>(null);
  let lihatGeser = $state(false);
  let isiTotal = $state<string | null>(null);
  let lihatBelum = $state(false);

  onMount(async () => {
    try {
      const ta = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (ta) {
        tahun = ta.tahun;
        anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: ta.id })).id;
        await muat();
      }
    } catch (e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    data = await invoke<DaftarAncer>("get_ancer_ancer", { anggaranId });
  }

  async function jalankan(aksi: () => Promise<unknown>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); await muat(); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  let pakaiPer = $derived(terpakai(data?.belanja ?? []));
  let totalBaris = $derived(data?.ancer.reduce((n, a) => n + a.pagu, 0) ?? 0);
  /** Total dari Bapeda. Kalau belum diisi, jumlah semua baris. */
  let totalAncer = $derived(data?.total ?? totalBaris);
  const tepat = (a: number, b: number) => Math.abs(a - b) < 0.5;
  let subIkut = $derived(data?.sub.filter(s => s.ikut) ?? []);
  /** Semua belanja di sub kegiatan yang terkena, termasuk yang belum ditandai */
  let totalInput = $derived(jumlah(data?.belanja.flatMap(b => b.item) ?? []));

  /** Pergeseran dari angka Bapeda yang terbaca dari input. Baris yang belum diisi bukan pergeseran. */
  let geser = $derived.by(() => {
    const beda = (data?.ancer ?? []).filter(a => pakaiPer.has(a.id))
      .map(a => ({ id: a.id, uraian: a.uraian, nilai: (pakaiPer.get(a.id) ?? 0) - a.pagu }))
      .filter(x => Math.abs(x.nilai) >= 0.5)
      .toSorted((x, y) => Math.abs(y.nilai) - Math.abs(x.nilai));
    const tambah = beda.filter(x => x.nilai > 0), kurang = beda.filter(x => x.nilai < 0);
    const total = (d: typeof beda) => Math.abs(d.reduce((n, x) => n + x.nilai, 0));
    return { tambah, kurang, totalTambah: total(tambah), totalKurang: total(kurang) };
  });

  let programSub = $derived.by(() => {
    const hasil: { kode: string; uraian: string; sub: SubAncer[] }[] = [];
    for (const s of data?.sub ?? []) {
      let p = hasil.find(x => x.kode === s.program_kode);
      if (!p) hasil.push(p = { kode: s.program_kode, uraian: s.program_uraian, sub: [] });
      p.sub.push(s);
    }
    return hasil;
  });

  /** Belanja yang memakai satu ancer-ancer, hanya dengan item yang ditandai, urut sub kegiatan */
  const pemakai = (id: number) => (data?.belanja ?? [])
    .map(b => ({ ...b, item: b.item.filter(i => i.ancer_id === id) }))
    .filter(b => b.item.length)
    .toSorted((a, b) => a.sub_kode.localeCompare(b.sub_kode));

  /** Digabung per sub kegiatan: satu sub bisa memakai beberapa rekening untuk ancer-ancer yang sama */
  function perSub(id: number) {
    const hasil: { sub_id: number; kode: string; uraian: string; belanja: Belanja[]; total: number }[] = [];
    for (const b of pemakai(id)) {
      let s = hasil.find(x => x.sub_id === b.sub_id);
      if (!s) hasil.push(s = { sub_id: b.sub_id, kode: b.sub_kode, uraian: b.sub_uraian, belanja: [], total: 0 });
      s.belanja.push(b);
      s.total += jumlah(b.item);
    }
    return hasil;
  }

  let belum = $derived((data?.belanja ?? [])
    .map(b => ({ ...b, item: b.item.filter(i => i.ancer_id === null) })).filter(b => b.item.length));

  function buka(id: number) {
    const s = new Set(dibuka);
    s.has(id) ? s.delete(id) : s.add(id);
    dibuka = s;
  }

  const simpanIsian = () => jalankan(async () => {
    if (!isian) return;
    const baris: BarisAncer = { kelompok: isian.kelompok.trim() || null, uraian: isian.uraian, pagu: parseFloat(isian.pagu) || 0 };
    if (isian.id === null) await invoke("tambah_ancer_ancer", { anggaranId, baris: [baris] });
    else await invoke("ubah_ancer_ancer", { id: isian.id, baris });
    isian = null;
  });

  async function hapus(a: AncerAncer) {
    if (!(await tanya(`Hapus ancer-ancer "${a.uraian}"? Rincian belanjanya tetap ada, hanya penandanya yang hilang.`))) return;
    await jalankan(() => invoke("hapus_ancer_ancer", { id: a.id }));
  }

  function centangSub(sub: SubAncer[], ya: boolean) {
    const s = new Set(memilihSub);
    for (const x of sub) ya ? s.add(x.master_id) : s.delete(x.master_id);
    memilihSub = s;
  }

  const simpanSub = () => jalankan(async () => {
    if (!memilihSub) return;
    await invoke("set_sub_ancer_ancer", { anggaranId, masterIds: [...memilihSub] });
    memilihSub = null;
  });

  const simpanTotal = () => jalankan(async () => {
    await invoke("set_total_ancer_ancer", { anggaranId, total: isiTotal ? parseFloat(isiTotal) : null });
    isiTotal = null;
  });

  async function periksaTempelan() {
    try { hasilTempel = await invoke<Tempelan>("baca_tempelan_ancer_ancer", { teks }); }
    catch (e) { toast.error(String(e)); }
  }

  const simpanTempelan = () => jalankan(async () => {
    const n = await invoke<number>("tempel_ancer_ancer", { anggaranId, ...hasilTempel });
    tutupTempel();
    toast.success(`${n} ancer-ancer ditambahkan`);
  });

  function tutupTempel() { menempel = false; teks = ""; hasilTempel = null; }

  const pakai = (ya: boolean) => jalankan(() => invoke("set_pakai_ancer_ancer", { anggaranId, pakai: ya }));
</script>

<div class="page-header">
  <div><a href="/anggaran/sub" style="font-size:12px; color:var(--text-2);">← Rincian Belanja</a></div>
  <h2>Ancer-ancer pagu{tahun ? ` ${tahun}` : ""}</h2>
  <p>Batas belanja dari Bapeda, berapa persen yang terpakai, dan sub kegiatan mana yang memakainya</p>
</div>

{#if loading}
  <p class="info">Memuat...</p>
{:else if !data}
  <div class="card tengah"><a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a></div>
{:else if !data.tahap_awal}
  <div class="card tengah">
    <h3>Ancer-ancer sudah selesai dipakai</h3>
    <p>Anggaran {tahun} sudah masuk tahap RKA. Sejak tahap ini acuannya pagu tiap sub kegiatan.</p>
    <a href="/anggaran/sub" class="btn btn-primary">Buka rincian belanja</a>
  </div>
{:else if !data.pakai}
  <div class="card tengah">
    <h3>Pakai ancer-ancer dari Bapeda?</h3>
    <p>
      Anda memasukkan batas tiap belanja, misalnya Alat Tulis Kantor, lalu menandai rincian yang memakainya.
      Ini pilihan dan hanya untuk tahap sebelum RKA. Tanpa ini, penyusunan berjalan seperti biasa.
    </p>
    <button class="btn btn-primary" disabled={sibuk} onclick={() => pakai(true)}>Pakai ancer-ancer</button>
    {#if data.ancer.length}<p class="kecil">{data.ancer.length} ancer-ancer yang pernah diisi masih tersimpan.</p>{/if}
  </div>
{:else}
  <div class="atas">
    <div>
      <div class="kecil">{data.total === null ? "Jumlah ancer-ancer" : "Total dari Bapeda"}</div>
      <strong>{formatRp(totalAncer)}</strong>
      <button class="tautan" onclick={() => isiTotal = data?.total == null ? "" : String(data.total)}>{data.total === null ? "Isi total dari Bapeda" : "Ubah"}</button>
    </div>
    <div>
      <div class="kecil">Diinput di {subIkut.length} sub kegiatan</div>
      <strong>{formatRp(totalInput)}</strong>
      <button class="tautan" onclick={() => memilihSub = new Set(subIkut.map(s => s.master_id))}>Pilih sub kegiatan</button>
    </div>
    <div>
      <div class="kecil">{tepat(totalInput, totalAncer) ? "Total" : totalInput > totalAncer ? "Melebihi total" : "Kurang dari total"}</div>
      <strong class:lebih={melebihi(totalInput, totalAncer)} class:pas={tepat(totalInput, totalAncer)}>
        {tepat(totalInput, totalAncer) ? "Sudah tepat" : formatRp(Math.abs(totalAncer - totalInput))}
      </strong>
    </div>
    <div class="aksi">
      <button class="btn btn-ghost" disabled={sibuk} onclick={() => pakai(false)} title="Daftar dan penandanya tetap tersimpan">Berhenti memakai</button>
      <button class="btn btn-ghost" onclick={() => isian = { id: null, kelompok: data?.ancer.at(-1)?.kelompok ?? "", uraian: "", pagu: "" }}>+ Satu baris</button>
      <button class="btn btn-primary" onclick={() => menempel = true}>Tempel dari spreadsheet</button>
    </div>
  </div>

  {#if data.total !== null && data.ancer.length && !tepat(totalBaris, data.total)}
    <p class="info selisih">
      Jumlah semua baris {formatRp(totalBaris)}, {totalBaris > data.total ? "lebih" : "kurang"} {formatRp(Math.abs(totalBaris - data.total))} dari total Bapeda.
    </p>
  {/if}

  {#if data.ancer.length === 0}
    <div class="card tengah">
      <h3>Belum ada ancer-ancer</h3>
      <p>Salin kolom uraian dan pagu dari spreadsheet Bapeda, lalu tempel di sini.</p>
    </div>
  {:else}
    {#if geser.tambah.length || geser.kurang.length}
      <div class="card tabel">
        <button class="nama belum" aria-expanded={lihatGeser} onclick={() => lihatGeser = !lihatGeser}>
          <span aria-hidden="true" class="panah">{lihatGeser ? "▾" : "▸"}</span>
          <span>Pergeseran dari angka Bapeda<span class="kecil blok">Terbaca dari rincian: bertambah {formatRp(geser.totalTambah)} di {geser.tambah.length} baris, berkurang {formatRp(geser.totalKurang)} di {geser.kurang.length} baris</span></span>
        </button>
        {#if lihatGeser}
          <div class="pemakai geser">
            {#each [{ judul: "Bertambah", isi: geser.tambah, tanda: "+" }, { judul: "Berkurang", isi: geser.kurang, tanda: "−" }] as k (k.judul)}
              <div>
                <div class="kecil">{k.judul}</div>
                {#each k.isi as x (x.id)}
                  <div class="sub"><span>{x.uraian}</span><b>{k.tanda} {formatRp(Math.abs(x.nilai))}</b></div>
                {:else}<div class="sub kecil">Tidak ada</div>{/each}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    <div class="card tabel">
      {#each data.ancer as a, n (a.id)}
        {@const pakaiIni = pakaiPer.get(a.id) ?? 0}
        {@const lebih = melebihi(pakaiIni, a.pagu)}
        {@const sub = perSub(a.id)}
        {#if a.kelompok && a.kelompok !== data.ancer[n - 1]?.kelompok}<div class="kelompok">{a.kelompok}</div>{/if}
        <div class="baris">
          <button class="nama" aria-expanded={dibuka.has(a.id)} disabled={!sub.length} onclick={() => buka(a.id)}>
            <span aria-hidden="true" class="panah">{!sub.length ? "" : dibuka.has(a.id) ? "▾" : "▸"}</span>
            <span>{a.uraian}<span class="kecil blok">{sub.length ? `Dipakai ${sub.length} sub kegiatan` : "Belum dipakai"}</span></span>
          </button>
          <div class="ukur">
            <div class="kecil"><b class:lewat={lebih}>{tulisPersen(pakaiIni, a.pagu)}</b> terpakai</div>
            <div class="bilah"><div class:penuh={lebih} style="width:{a.pagu > 0 ? Math.min(100, pakaiIni / a.pagu * 100) : pakaiIni > 0 ? 100 : 0}%"></div></div>
          </div>
          <div class="nominal">{formatRp(pakaiIni)}<span class="kecil blok">dari {formatRp(a.pagu)}</span></div>
          <div class="nominal" class:lewat={lebih}>{formatRp(Math.abs(a.pagu - pakaiIni))}<span class="kecil blok">{lebih ? "lebih" : "sisa"}</span></div>
          <div class="tombol">
            <button class="btn btn-ghost" onclick={() => menandai = a}>Tandai belanja</button>
            <button class="btn btn-ghost" onclick={() => isian = { id: a.id, kelompok: a.kelompok ?? "", uraian: a.uraian, pagu: String(a.pagu) }}>Ubah</button>
            <button class="btn btn-ghost" onclick={() => hapus(a)}>Hapus</button>
          </div>
        </div>
        {#if dibuka.has(a.id)}
          <div class="pemakai">
            {#each sub as s (s.sub_id)}
              <div class="sub">
                <a href="/anggaran/sub/{s.sub_id}"><span class="kode">{s.kode}</span> {s.uraian}</a>
                <span class="kecil">{tulisPersen(s.total, a.pagu)}</span>
                <b>{formatRp(s.total)}</b>
              </div>
              {#each s.belanja as b (b.rincian_rekening_id)}
                {#each b.item as i (i.id)}
                  <div class="sub item"><span>{i.uraian || b.rekening_uraian}</span><span>{formatRp(i.jumlah)}</span></div>
                {/each}
              {/each}
            {/each}
          </div>
        {/if}
      {/each}
    </div>

    {#if belum.length}
      <div class="card tabel">
        <button class="nama belum" aria-expanded={lihatBelum} onclick={() => lihatBelum = !lihatBelum}>
          <span aria-hidden="true" class="panah">{lihatBelum ? "▾" : "▸"}</span>
          <span>Belum memakai ancer-ancer<span class="kecil blok">{belum.reduce((n, b) => n + b.item.length, 0)} item belanja, {formatRp(belum.reduce((n, b) => n + jumlah(b.item), 0))}</span></span>
        </button>
        {#if lihatBelum}
          <div class="pemakai">
            {#each belum as b (b.rincian_rekening_id)}
              <div class="sub">
                <a href="/anggaran/sub/{b.sub_id}">{b.rekening_uraian}<span class="kecil blok">{b.sub_kode} {b.sub_uraian}</span></a>
                <b>{formatRp(jumlah(b.item))}</b>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
{/if}

{#if menandai && data && anggaranId !== null}
  <TandaiAncer {anggaranId} ancer={menandai} semuaAncer={data.ancer} belanja={data.belanja}
    onclose={() => menandai = null} onselesai={() => { menandai = null; muat().catch(e => toast.error(String(e))); }} />
{/if}

<Modal open={isian !== null} judul={isian?.id === null ? "Tambah ancer-ancer" : "Ubah ancer-ancer"} onclose={() => isian = null}>
  {#if isian}
    <form class="isian" onsubmit={(e) => { e.preventDefault(); simpanIsian(); }}>
      <div><label class="label" for="aa-uraian">Uraian</label><input id="aa-uraian" class="input" bind:value={isian.uraian} placeholder="Alat Tulis Kantor" /></div>
      <div><label class="label" for="aa-pagu">Ancer-ancer</label><InputRupiah id="aa-pagu" bind:value={isian.pagu} placeholder="0" /></div>
      <div><label class="label" for="aa-kel">Kelompok, boleh kosong</label><input id="aa-kel" class="input" bind:value={isian.kelompok} placeholder="Belanja Operasional Kesekretariatan" /></div>
      <div class="aksi">
        <button class="btn btn-primary" disabled={sibuk || !isian.uraian.trim() || !isian.pagu}>Simpan</button>
        <button type="button" class="btn btn-ghost" onclick={() => isian = null}>Batal</button>
      </div>
    </form>
  {/if}
</Modal>

<Modal open={memilihSub !== null} judul="Sub kegiatan yang terkena ancer-ancer" lebar={720} onclose={() => memilihSub = null}>
  {#if memilihSub}
    {@const dipilih = memilihSub}
    <p class="info">Hanya belanja di sub kegiatan yang dicentang yang dihitung. Penanda di sub kegiatan lain tetap tersimpan.</p>
    <div class="pratinjau">
      {#each programSub as p (p.kode)}
        {@const n = p.sub.filter(s => dipilih.has(s.master_id)).length}
        <label class="pilih program">
          <input type="checkbox" checked={n === p.sub.length} indeterminate={n > 0 && n < p.sub.length}
            onchange={(e) => centangSub(p.sub, e.currentTarget.checked)} />
          <span>{p.uraian}<span class="kecil blok">{n} dari {p.sub.length} sub kegiatan</span></span>
        </label>
        {#each p.sub as s, i (s.id)}
          <KepalaKegiatan kode={s.kode} sebelum={p.sub[i - 1]?.kode ?? s.program_kode + ".0.0.0"} />
          <label class="pilih">
            <input type="checkbox" checked={dipilih.has(s.master_id)} onchange={(e) => centangSub([s], e.currentTarget.checked)} />
            <span><span class="kode">{s.kode}</span> {s.uraian}</span>
          </label>
        {/each}
      {:else}<p class="info">Belum ada sub kegiatan di anggaran ini.</p>{/each}
    </div>
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk} onclick={simpanSub}>Simpan {dipilih.size} sub kegiatan</button>
      <button class="btn btn-ghost" onclick={() => memilihSub = null}>Batal</button>
    </div>
  {/if}
</Modal>

<Modal open={isiTotal !== null} judul="Total dari Bapeda" onclose={() => isiTotal = null}>
  <form class="isian" onsubmit={(e) => { e.preventDefault(); simpanTotal(); }}>
    <p class="info">Belanja di sub kegiatan yang terkena dibandingkan dengan total ini. Kosongkan untuk memakai jumlah semua baris.</p>
    <InputRupiah aria-label="Total dari Bapeda" bind:value={() => isiTotal ?? "", v => isiTotal = v} placeholder="0" />
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk}>Simpan</button>
      <button type="button" class="btn btn-ghost" onclick={() => isiTotal = null}>Batal</button>
    </div>
  </form>
</Modal>

<Modal open={menempel} judul="Tempel dari spreadsheet" lebar={720} onclose={tutupTempel}>
  {#if !hasilTempel}
    <p class="info">Pilih sel uraian sampai pagu di spreadsheet, salin, lalu tempel di bawah. Judul dan baris jumlah boleh ikut.</p>
    <textarea class="input" rows="12" aria-label="Tempelan" bind:value={teks} placeholder={"Alat Tulis Kantor\t1.000.000\nKertas dan Cover\t2.000.000"}></textarea>
    <div class="aksi">
      <button class="btn btn-primary" disabled={!teks.trim()} onclick={periksaTempelan}>Periksa</button>
      <button class="btn btn-ghost" onclick={tutupTempel}>Batal</button>
    </div>
  {:else}
    {@const jumlahBaris = hasilTempel.baris.reduce((n, b) => n + b.pagu, 0)}
    <p class="info">{hasilTempel.baris.length} baris terbaca, jumlahnya <strong>{formatRp(jumlahBaris)}</strong>. Belum ada yang disimpan.</p>
    {#if hasilTempel.total !== null && !tepat(hasilTempel.total, jumlahBaris)}
      <p class="info selisih">Baris jumlah di spreadsheet {formatRp(hasilTempel.total)}, selisih {formatRp(Math.abs(hasilTempel.total - jumlahBaris))}. Yang dipakai sebagai total dari Bapeda adalah angka spreadsheet.</p>
    {/if}
    <div class="pratinjau">
      {#each hasilTempel.baris as b}
        <div class="sub"><span>{b.uraian}{#if b.kelompok}<span class="kecil blok">{b.kelompok}</span>{/if}</span><b>{formatRp(b.pagu)}</b></div>
      {/each}
    </div>
    {#if data?.ancer.length}<p class="info">Ditambahkan di bawah {data.ancer.length} ancer-ancer yang sudah ada.</p>{/if}
    <div class="aksi">
      <button class="btn btn-primary" disabled={sibuk} onclick={simpanTempelan}>Simpan</button>
      <button class="btn btn-ghost" onclick={() => hasilTempel = null}>Kembali</button>
    </div>
  {/if}
</Modal>

<style>
  .info { font-size: 13px; color: var(--text-2); margin-bottom: 10px; }
  .kecil { font-size:12px; font-weight: 400; color: var(--text-2); }
  .blok { display: block; }
  .lebih { color: var(--danger); }
  .pas { color: var(--success); }
  .lewat, .kecil .lewat, .selisih { color: var(--warning); }
  .tautan { padding: 0; border: none; background: none; color: var(--accent); font: inherit; font-size: 12px; cursor: pointer; }
  .tautan:hover { text-decoration: underline; }
  .tengah { padding: 40px; text-align: center; }
  .tengah h3 { font-size: 16px; }
  .tengah p { max-width: 560px; margin: 8px auto 16px; font-size: 13px; color: var(--text-2); }
  .atas { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 28px; margin-bottom: 16px; }
  .atas strong { font-size: 17px; font-variant-numeric: tabular-nums; }
  .atas .aksi { margin: 0 0 0 auto; }
  .aksi { display: flex; gap: 8px; margin-top: 12px; }
  .tabel { margin-bottom: 16px; overflow: hidden; }
  .kelompok { padding: 8px 16px; font-size: 12px; font-weight: 700; background: var(--surface-2); border-bottom: 1px solid var(--border); }
  .baris { display: flex; align-items: center; gap: 16px; padding: 10px 16px; border-bottom: 1px solid var(--border); font-size: 13px; }
  .nama { display: flex; flex: 1; gap: 8px; min-width: 0; padding: 0; border: none; background: none; color: inherit; font: inherit; font-weight: 600; text-align: left; cursor: pointer; overflow-wrap: anywhere; }
  .nama:disabled { cursor: default; }
  .belum { padding: 12px 16px; font-size: 13px; }
  .panah { width: 12px; flex-shrink: 0; color: var(--text-2); }
  .ukur { width: 120px; flex-shrink: 0; }
  .bilah { height: 6px; margin-top: 4px; border-radius: 3px; background: var(--surface-2); overflow: hidden; }
  .bilah div { height: 100%; background: var(--accent); }
  .bilah .penuh { background: var(--warning); }
  .nominal { width: 124px; flex-shrink: 0; text-align: right; font-variant-numeric: tabular-nums; }
  .tombol { display: flex; gap: 6px; }
  .tombol .btn { font-size:12px; padding: 4px 8px; }
  .pemakai { padding: 4px 16px 10px 36px; border-bottom: 1px solid var(--border); background: var(--surface-2); }
  .sub { display: flex; align-items: baseline; gap: 14px; padding: 7px 0 3px; font-size: 13px; font-variant-numeric: tabular-nums; }
  .sub > :first-child { flex: 1; min-width: 0; }
  .sub a:hover { color: var(--accent); }
  .kode { font-family: monospace; font-size: 12px; color: var(--text-2); }
  .item { padding: 1px 0 1px 16px; font-size: 12px; color: var(--text-2); }
  .geser { display: grid; grid-template-columns: 1fr 1fr; gap: 32px; padding-top: 10px; }
  .pilih { display: flex; align-items: baseline; gap: 10px; padding: 5px 0 5px 24px; font-size: 13px; cursor: pointer; }
  .program { padding: 12px 0 5px; font-weight: 600; }
  .isian { display: flex; flex-direction: column; gap: 14px; }
  .isian .label { display: block; margin-bottom: 6px; }
  textarea { font-family: monospace; font-size: 12px; resize: vertical; white-space: pre; }
  .pratinjau { max-height: 44vh; overflow-y: auto; padding: 0 12px 8px; border: 1px solid var(--border); border-radius: 6px; margin-bottom: 10px; }
</style>
