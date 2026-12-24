<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { formatRp, formatWaktu } from "$lib/format";
  import { PILIHAN_BULAN } from "$lib/gaji";
  import { namaBulan } from "$lib/kredit";
  import { toast } from "$lib/stores/toast";
  import Modal from "$lib/components/Modal.svelte";

  interface Item {
    id: number; uraian: string; spesifikasi: string; kelompok: string; satuan: string; volume: number; harga: number;
    sd_lalu: number; bulan_ini: number | null; nilai: number;
  }
  interface Rekening { kode: string; uraian: string; nilai: number; lpj: number | null; item: Item[]; }
  interface Sub { kode: string; uraian: string; program: string; bidang: string | null; rekening: Rekening[]; }
  interface Bidang { nama: string; sub: number; item: number; masuk: (string | null)[]; }
  interface Daftar { tahun: number; dasar: string; bidang: Bidang[]; sub: Sub[]; }
  interface Masuk { bidang: string; bulan: number; terisi: number; kosong: number; tidak_dikenali: string[]; }
  type Saringan = "terpakai" | "lebih" | "beda" | "semua";

  let memuat = $state(true);
  let sibuk = $state(false);
  let anggaranId = $state<number | null>(null);
  let bulan = $state(String(new Date().getMonth() + 1));
  let data = $state<Daftar | null>(null);
  let hasil = $state<Masuk[] | null>(null);
  let mengatur = $state(false);
  let saringan = $state<Saringan>("terpakai");
  let cari = $state("");
  let buka = $state<Record<string, boolean>>({});

  const terpakai = (i: Item) => i.sd_lalu + (i.bulan_ini ?? 0);
  const lebih = (i: Item) => terpakai(i) > i.volume + 0.005;
  const beda = (r: Rekening) => r.lpj !== null && Math.abs(r.lpj - r.nilai) >= 1;
  const tulisVolume = (n: number) => new Intl.NumberFormat("id-ID", { maximumFractionDigits: 2 }).format(n || 0);

  const rekening = $derived(data?.sub.flatMap(s => s.rekening) ?? []);
  const adaLpj = $derived(rekening.some(r => r.lpj !== null));
  const jumlah = $derived({
    terpakai: rekening.flatMap(r => r.item).filter(i => terpakai(i) > 0).length,
    lebih: rekening.flatMap(r => r.item).filter(lebih).length,
    beda: rekening.filter(beda).length,
    semua: rekening.flatMap(r => r.item).length,
  });
  const tanpaBidang = $derived(data?.sub.filter(s => !s.bidang).length ?? 0);
  const program = $derived.by(() => {
    const p = new Map<string, Sub[]>();
    for (const s of data?.sub ?? []) p.set(s.program, [...(p.get(s.program) ?? []), s]);
    return [...p];
  });
  const tampil = $derived.by(() => {
    const kata = cari.trim().toLowerCase();
    return (data?.sub ?? []).flatMap(s => {
      const rek = s.rekening.flatMap(r => {
        if (saringan === "beda" && !beda(r)) return [];
        const item = r.item.filter(i =>
          (saringan === "terpakai" ? terpakai(i) > 0 : saringan === "lebih" ? lebih(i) : true)
          && (!kata || `${s.kode} ${s.uraian} ${s.bidang ?? ""} ${r.kode} ${r.uraian} ${i.uraian} ${i.spesifikasi}`.toLowerCase().includes(kata)));
        return item.length ? [{ ...r, item }] : [];
      });
      return rek.length ? [{ ...s, rekening: rek }] : [];
    });
  });
  const terbuka = (kode: string) => buka[kode] ?? (saringan !== "semua" || cari.trim() !== "");

  onMount(async () => {
    try {
      const t = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id })).id;
      await muat();
    } catch (e) { toast.error(String(e)); }
    finally { memuat = false; }
  });

  async function muat() {
    data = await invoke<Daftar>("get_realisasi_volume", { anggaranId, bulan: Number(bulan) });
  }
  const muatUlang = () => muat().catch(e => toast.error(String(e)));

  async function buatLembar() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const folder = await open({ directory: true, title: "Simpan lembar di folder" });
      if (!folder) return;
      sibuk = true;
      const nama = await invoke<string[]>("buat_lembar_volume", { anggaranId, bulan: Number(bulan), folder });
      toast.success(`${nama.length} lembar tersimpan di ${folder}`);
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  async function masukkan() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const paths = await open({ multiple: true, filters: [{ name: "Lembar dari bidang", extensions: ["xlsx"] }] });
      if (!paths?.length) return;
      sibuk = true;
      hasil = await invoke<Masuk[]>("masukkan_lembar_volume", { anggaranId, paths });
      bulan = String(Math.max(...hasil.map(h => h.bulan)));
      saringan = "terpakai";
      await muat();
    } catch (e) { toast.error(String(e), 10000); }
    finally { sibuk = false; }
  }

  async function atur(sub: Sub[], bidang: string) {
    try {
      await invoke("atur_bidang_sub_kegiatan", { anggaranId, kodeSub: sub.map(s => s.kode), bidang });
      await muat();
    } catch (e) { toast.error(String(e)); }
  }
  const bidangProgram = (sub: Sub[]) => sub.every(s => s.bidang === sub[0].bidang) ? sub[0].bidang ?? "" : "";
</script>

<div class="page-header kepala">
  <div>
    <h2>Realisasi Volume</h2>
    <p>Volume yang terpakai tiap item, dikumpulkan dari lembar Excel yang diisi bidang dan sekretariat setiap bulan.</p>
  </div>
  {#if data?.sub.length}
    <div class="aksi">
      <select class="input bulan" aria-label="Bulan" bind:value={bulan} onchange={muatUlang}>{#each PILIHAN_BULAN as b}<option value={b.id}>{b.nama}</option>{/each}</select>
      <button class="btn btn-ghost" disabled={sibuk || !data.bidang.length} onclick={buatLembar}>Buat lembar</button>
      <button class="btn btn-primary" disabled={sibuk} onclick={masukkan}>{sibuk ? "Memproses..." : "Masukkan lembar"}</button>
    </div>
  {/if}
</div>

{#if memuat}
  <p class="info">Memuat...</p>
{:else if anggaranId === null}
  <div class="card kosong"><p class="info">Belum ada tahun anggaran aktif.</p><a class="btn btn-primary" href="/tahun-anggaran">Buat tahun anggaran</a></div>
{:else if !data?.sub.length}
  <div class="card kosong"><p class="info">Belum ada rincian belanja di tahun ini, jadi belum ada item yang bisa dibuatkan lembar.</p><a class="btn btn-primary" href="/anggaran/sub">Buka Rincian Belanja</a></div>
{:else}
  <div class="card daftar jarak">
    <table>
      <thead><tr><th>Bidang</th><th class="kanan">Sub kegiatan</th><th class="kanan">Item</th><th>Lembar {namaBulan(Number(bulan))}</th><th class="kanan"><button class="btn btn-ghost kecil-btn" onclick={() => mengatur = true}>Atur bidang</button></th></tr></thead>
      <tbody>
        {#each data.bidang as b (b.nama)}
          {@const waktu = b.masuk[Number(bulan) - 1]}
          <tr><td>{b.nama}</td><td class="kanan">{b.sub}</td><td class="kanan">{b.item}</td><td colspan="2">{#if waktu}Masuk {formatWaktu(waktu)}{:else}<span class="redup">Belum masuk</span>{/if}</td></tr>
        {/each}
        {#if tanpaBidang}
          <tr><td colspan="5" class="awas">{tanpaBidang} sub kegiatan belum punya bidang, jadi belum ikut dibuatkan lembar. Tentukan lewat Atur bidang.</td></tr>
        {/if}
      </tbody>
    </table>
  </div>

  <div class="cara">
    {#each [["terpakai", `Sudah terpakai (${jumlah.terpakai})`], ["lebih", `Melebihi volume (${jumlah.lebih})`], ...(adaLpj ? [["beda", `Beda dengan LPJ (${jumlah.beda})`]] : []), ["semua", `Semua item (${jumlah.semua})`]] as [id, label]}
      <button class="btn btn-ghost" class:dipilih={saringan === id} aria-pressed={saringan === id} onclick={() => { saringan = id as Saringan; buka = {}; }}>{label}</button>
    {/each}
    <input class="input cari" type="search" placeholder="Cari item, sub kegiatan, atau bidang" aria-label="Cari item, sub kegiatan, atau bidang" bind:value={cari} />
  </div>
  <p class="info jarak">
    Item menurut {data.dasar}. Rekening gaji tidak ikut, karena dijaga lewat Gaji & TPP.
    {#if !adaLpj}Unggah LPJ {namaBulan(Number(bulan))} di <a class="tautan" href="/anggaran/kredit">Penjagaan Kredit</a> untuk mencocokkan nilainya.{/if}
  </p>

  {#if !tampil.length}
    <div class="card kosong"><p class="info">{cari.trim() ? "Tidak ada yang cocok dengan pencarian ini." : saringan === "terpakai" ? `Belum ada volume yang tercatat sampai ${namaBulan(Number(bulan))}. Buat lembarnya, kirim ke bidang, lalu masukkan setelah diisi.` : saringan === "lebih" ? "Tidak ada item yang terpakai melebihi volumenya." : "Semua rekening sama dengan LPJ."}</p></div>
  {:else}
    <div class="card daftar">
      <table>
        <thead><tr><th>Item</th><th class="kanan">Volume</th><th class="kanan">Terpakai</th><th class="kanan">Bulan ini</th><th class="kanan">Sisa</th><th class="kanan">Nilai terpakai</th></tr></thead>
        {#each tampil as s (s.kode)}
          <tbody>
            <tr class="sub">
              <td colspan="6">
                <button class="lipat" aria-expanded={terbuka(s.kode)} onclick={() => buka[s.kode] = !terbuka(s.kode)}>
                  <span class="panah" aria-hidden="true">{terbuka(s.kode) ? "▾" : "▸"}</span>
                  <span><span class="kode">{s.kode}</span> <span class="redup">{s.bidang ?? "Belum ada bidang"}</span><br />{s.uraian}</span>
                </button>
              </td>
            </tr>
            {#if terbuka(s.kode)}
              {#each s.rekening as r (r.kode)}
                <tr class="rek">
                  <td colspan="5" class="anak"><span class="kode">{r.kode}</span> {r.uraian}</td>
                  <td class="kanan">{formatRp(r.nilai)}{#if r.lpj !== null}<br /><span class="kecil" class:awas={beda(r)}>{beda(r) ? `LPJ ${formatRp(r.lpj)}` : "Sama dengan LPJ"}</span>{/if}</td>
                </tr>
                {#each r.item as i (i.id)}
                  <tr>
                    <td class="cucu">{i.uraian}{#if i.spesifikasi}<br /><span class="kecil">{i.spesifikasi}</span>{/if}</td>
                    <td class="kanan">{#if i.volume}{tulisVolume(i.volume)}{:else}<span class="awas">Tidak ada lagi</span>{/if}<br /><span class="kecil">{i.satuan}</span></td>
                    <td class="kanan">{tulisVolume(terpakai(i))}</td>
                    <td class="kanan">{i.bulan_ini === null ? "-" : tulisVolume(i.bulan_ini)}</td>
                    <td class="kanan" class:lebih={lebih(i)}>{tulisVolume(i.volume - terpakai(i))}</td>
                    <td class="kanan">{formatRp(i.nilai)}<br /><span class="kecil">dari {formatRp(i.volume * i.harga)}</span></td>
                  </tr>
                {/each}
              {/each}
            {/if}
          </tbody>
        {/each}
      </table>
    </div>
  {/if}
{/if}

<Modal open={mengatur} judul="Atur bidang pelaksana" lebar={760} onclose={() => mengatur = false}>
  <p class="info">Tulis nama bidang di baris program untuk semua sub kegiatannya, atau di satu sub kegiatan saja. Tersimpan setelah pindah kotak.</p>
  <datalist id="nama-bidang">{#each data?.bidang ?? [] as b}<option value={b.nama}></option>{/each}</datalist>
  {#each program as [nama, sub] (nama)}
    <div class="atur program"><span>{nama}</span><input class="input" list="nama-bidang" aria-label="Bidang untuk {nama}" placeholder={bidangProgram(sub) ? "" : sub.some(s => s.bidang) ? "Berbeda-beda" : "Belum ditentukan"} value={bidangProgram(sub)} onchange={e => atur(sub, e.currentTarget.value)} /></div>
    <details>
      <summary>{sub.length} sub kegiatan</summary>
      {#each sub as s (s.kode)}
        <div class="atur"><span><span class="kode">{s.kode}</span><br />{s.uraian}</span><input class="input" list="nama-bidang" aria-label="Bidang untuk {s.uraian}" placeholder="Belum ditentukan" value={s.bidang ?? ""} onchange={e => atur([s], e.currentTarget.value)} /></div>
      {/each}
    </details>
  {/each}
  <div class="tutup"><button class="btn btn-primary" onclick={() => mengatur = false}>Selesai</button></div>
</Modal>

<Modal open={hasil !== null} judul="Lembar sudah masuk" onclose={() => hasil = null}>
  {#each hasil ?? [] as h}
    <p class="hasil"><strong>{h.bidang}, {namaBulan(h.bulan)}</strong><br />{h.terisi} item terisi{h.kosong ? `, ${h.kosong} dibiarkan kosong` : ""}.
      {#if h.tidak_dikenali.length}<br /><span class="awas">{h.tidak_dikenali.length} item tidak disimpan karena sudah tidak ada di anggaran: {h.tidak_dikenali.join(", ")}</span>{/if}</p>
  {/each}
  <div class="tutup"><button class="btn btn-primary" onclick={() => hasil = null}>Tutup</button></div>
</Modal>

<style>
  .kepala { display: flex; justify-content: space-between; align-items: flex-start; gap: 24px; }
  .aksi { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .bulan { width: 130px; }
  .info { font-size: 13px; color: var(--text-2); }
  .jarak { margin: 12px 0; }
  .tautan { color: var(--accent); }
  .kosong { padding: 40px; text-align: center; }
  .kosong .info { max-width: 560px; margin: 0 auto; }
  .kosong .btn { margin-top: 12px; }
  .cara { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .cari { width: 280px; margin-left: auto; }
  .dipilih { background: var(--surface-2); color: var(--text); border-color: var(--accent); }
  .daftar { padding: 0; overflow: hidden; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; }
  th, td { padding: 8px 14px; text-align: left; vertical-align: top; border-bottom: 1px solid var(--border); }
  th { font-size: 12px; color: var(--text-2); font-weight: 600; background: var(--surface-2); vertical-align: middle; }
  tbody:last-child tr:last-child td { border-bottom: none; }
  .kecil-btn { font-size: 12px; padding: 4px 10px; }
  .sub td { background: var(--surface-2); font-weight: 600; }
  .sub .kode, .sub .redup { font-weight: 400; }
  .rek td { font-weight: 600; }
  .rek .kecil { font-weight: 400; }
  .anak { padding-left: 34px; }
  .cucu { padding-left: 50px; }
  .lipat { display: flex; gap: 8px; padding: 0; border: none; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .panah { flex-shrink: 0; width: 12px; color: var(--text-2); }
  .kanan { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .kode { font-family: monospace; font-size: 12px; font-weight: 400; color: var(--text-2); }
  .kecil { font-size: 12px; color: var(--text-2); }
  .redup { color: var(--text-2); font-size: 12px; }
  .lebih { color: var(--danger); }
  .awas, .kecil.awas { color: var(--warning); }
  .atur { display: grid; grid-template-columns: 1fr 230px; gap: 16px; align-items: center; padding: 8px 0; font-size: 13px; }
  .program { margin-top: 10px; font-weight: 600; border-top: 1px solid var(--border); }
  summary { font-size: 12px; color: var(--text-2); cursor: pointer; }
  .hasil { font-size: 13px; margin-bottom: 12px; }
  .tutup { display: flex; justify-content: flex-end; margin-top: 16px; }
</style>
