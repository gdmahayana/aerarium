<script lang="ts">
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import { kabariHasilMuat, segarkanUjiCobaAktif, type HasilMuat, type RuangKerja } from "$lib/stores/ruang-kerja";
  import { barisInduk, type Jenjang } from "$lib/rekening";
  import { PEJABAT, adalahPergeseran, barisDasar, formatTanggal, urutanPergeseran, type KodePejabat, type Penetapan } from "$lib/tag";
  import CatatPergeseran from "$lib/components/CatatPergeseran.svelte";

  type Sumber = { jenis: "utama"; anggaran_id: number } | { jenis: "uji_coba" | "rekam" | "penetapan"; id: number };
  interface Pilihan { kunci: string; label: string; sumber: Sumber; }
  interface Geser { jenis: string; nama: string; nilai: number; mengubah_apbd: boolean; }
  interface ItemBerubah { label: string; status: string; selisih: number; perubahan: string[]; }
  interface Rekening { kode: string; uraian: string; induk: Jenjang[]; a: number; b: number; selisih: number; item: ItemBerubah[]; }
  interface Sub { kode: string; uraian: string; a: number; b: number; selisih: number; pagu: number; geser: Geser[]; rekening: Rekening[]; }
  interface Hasil {
    total_a: number;
    total_b: number;
    nilai_geser: number;
    geser: Geser[];
    mengubah_apbd: boolean;
    penyetuju: { pejabat: KodePejabat; jenis: string[] }[];
    sub_kegiatan: Sub[];
    benturan: { sub_kegiatan: string; item: string; realisasi: number; anggaran: number }[];
  }

  let loading = $state(true);
  let sibuk = $state(false);
  let tahun = $state(0);
  let anggaranId = $state<number | null>(null);
  let ruang = $state<RuangKerja | null>(null);
  let penetapan = $state<Penetapan[]>([]);
  let kunciRencana = $state("utama");
  let kunciAsal = $state("");
  let hasil = $state<Hasil | null>(null);
  let gagal = $state("");
  let mencatat = $state(false);

  let urutan = $derived(urutanPergeseran(penetapan));
  let resmi = $derived(urutan.resmi);

  let rencana = $derived<Pilihan[]>(!ruang ? [] : [
    { kunci: "utama", label: "Anggaran utama", sumber: { jenis: "utama", anggaran_id: anggaranId! } },
    ...ruang.uji_coba.map(u => ({ kunci: `u${u.id}`, label: `Uji coba: ${u.nama}`, sumber: { jenis: "uji_coba" as const, id: u.id } })),
    ...urutan.riwayat.filter(adalahPergeseran).toReversed().map(pilihanTag),
  ]);
  let asal = $derived<Pilihan[]>(!ruang ? [] : [
    ...penetapan.filter(p => p.sampai_item).toReversed().map(pilihanTag),
    ...ruang.rekam.filter(r => !penetapan.some(p => p.rekam_id === r.id))
      .map(r => ({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan ?? "(tanpa pesan)"}, ${formatWaktu(r.created_at)}`, sumber: { jenis: "rekam" as const, id: r.id } })),
  ]);
  let ujiCoba = $derived(ruang?.uji_coba.find(u => `u${u.id}` === kunciRencana) ?? null);
  let tercatat = $derived(penetapan.find(p => `p${p.id}` === kunciRencana) ?? null);
  let labelAsal = $derived(asal.find(p => p.kunci === kunciAsal)?.label ?? "");
  let asalResmi = $derived(resmi !== null && kunciAsal === `p${resmi.id}`);

  function pilihanTag(p: Penetapan): Pilihan {
    return { kunci: `p${p.id}`, label: `${p.nama}, ${formatTanggal(p.tanggal || p.created_at)}`, sumber: { jenis: "penetapan", id: p.id } };
  }

  onMount(async () => {
    try {
      const t = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!t) return;
      tahun = t.tahun;
      anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id })).id;
      await muat();
    } catch (e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    [ruang, penetapan] = await Promise.all([
      invoke<RuangKerja>("get_ruang_kerja", { anggaranId }),
      invoke<Penetapan[]>("get_penetapan", { anggaranId }),
    ]);
    // Tanpa ?lihat=, yang dibuka adalah yang sedang dikerjakan
    const lihat = $page.url.searchParams.get("lihat");
    kunciRencana = rencana.find(p => p.kunci === lihat)?.kunci
      ?? (ruang.uji_coba_aktif_id === null ? "utama" : `u${ruang.uji_coba_aktif_id}`);
    // Pergeseran yang sudah tercatat dibandingkan dengan tag yang digesernya
    const dari = tercatat ? tercatat.dasar_id : resmi?.id;
    kunciAsal = (asal.find(p => p.kunci === `p${dari}`) ?? asal[0])?.kunci ?? "";
    await periksa();
  }

  async function periksa() {
    const a = asal.find(p => p.kunci === kunciAsal), b = rencana.find(p => p.kunci === kunciRencana);
    if (!a || !b) { hasil = null; return; }
    gagal = "";
    try {
      const h = await invoke<Hasil>("periksa_pergeseran", { a: a.sumber, b: b.sumber });
      // Abaikan jawaban untuk pilihan yang sudah diganti lagi
      if (a.kunci === kunciAsal && b.kunci === kunciRencana) hasil = h;
    } catch (e) { hasil = null; gagal = String(e); }
  }

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const ubahIsi = (id: number | null) => jalankan(async () => {
    if (ruang?.uji_coba_aktif_id !== id) {
      const h = await invoke<HasilMuat>("pindah_uji_coba", { anggaranId, ujiCobaId: id });
      kabariHasilMuat(ujiCoba ? `Melanjutkan uji coba "${ujiCoba.nama}"` : "Kembali ke anggaran utama", h);
      await segarkanUjiCobaAktif();
    }
    await goto("/anggaran/sub");
  });

  const ekspor = () => jalankan(async () => {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const outputPath = await save({ filters: [{ name: "Excel", extensions: ["xlsx"] }], defaultPath: "Pergeseran_Anggaran.xlsx" });
    if (!outputPath) return;
    const sumber = (daftar: Pilihan[], kunci: string) => daftar.find(p => p.kunci === kunci)!.sumber;
    await invoke("export_bandingkan", { a: sumber(asal, kunciAsal), b: sumber(rencana, kunciRencana), hanyaBerubah: true, outputPath });
    toast.success("Rincian pergeseran tersimpan ke Excel");
  });

  const tanda = (n: number) => (n > 0 ? "+" : n < 0 ? "−" : "") + formatRp(Math.abs(n));
  const gabungKata = (xs: string[]) => xs.length < 2 ? xs.join("") : `${xs.slice(0, -1).join(", ")} dan ${xs.at(-1)}`;

  let judul = $derived.by(() => {
    if (!hasil) return "";
    if (!hasil.geser.length) return `Tidak ada yang bergeser dari ${labelAsal}`;
    if (hasil.mengubah_apbd) return tercatat ? "Dilakukan di luar Perubahan APBD" : "Harus lewat Perubahan APBD";
    const nama = gabungKata(hasil.penyetuju.map(p => PEJABAT[p.pejabat].nama));
    return tercatat ? `Disetujui ${nama}` : `Perlu persetujuan ${nama}`;
  });
</script>

{#snippet kelompok(judul: string, daftar: Rekening[])}
  <div class="kolom">
    <div class="kecil">{judul}</div>
    {#each daftar as r (r.kode)}
      <details>
        <summary>
          <span class="nama">
            {r.uraian || "(nama rekening belum ada)"}
            <span class="kecil blok">{r.kode}</span>
          </span>
          <span class="angka">
            {r.selisih ? tanda(r.selisih) : "tetap"}
            <span class="kecil blok">{r.selisih ? `${formatRp(r.a)} → ${formatRp(r.b)}` : formatRp(r.b)}</span>
          </span>
        </summary>
        <div class="kecil">{barisInduk(r.induk)}</div>
        {#each r.item as i}
          <div class="item">
            <span class="nama">
              {i.label}{i.status === "tambah" ? " (baru)" : i.status === "hapus" ? " (dihapus)" : ""}
              {#each i.perubahan as teks}<span class="kecil blok">{teks}</span>{/each}
            </span>
            {#if Math.abs(i.selisih) >= 0.5}<span class="angka">{tanda(i.selisih)}</span>{/if}
          </div>
        {/each}
      </details>
    {:else}
      <div class="kosong">Tidak ada</div>
    {/each}
  </div>
{/snippet}

<div class="page-header">
  <a href="/anggaran" class="kecil">← Anggaran</a>
  <h2>{ujiCoba ? `Geser: ${ujiCoba.nama}` : tercatat?.nama ?? `Pergeseran ${tahun || ""}`}</h2>
  <p>
    {#if tercatat}Pergeseran yang sudah dicatat, {formatTanggal(tercatat.tanggal)}
    {:else if ujiCoba}Uji coba. Lihat apa yang bergeser dan siapa yang perlu menyetujuinya
    {:else}Isi anggaran utama. Lihat apa yang bergeser, lalu catat setelah disahkan{/if}
  </p>
</div>

{#if loading}
  <p class="info">Memuat...</p>
{:else if !ruang || anggaranId === null}
  <div class="card pusat"><a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a></div>
{:else}
  {#if asal.length}
    <label class="asal">Bergeser dari
      <select class="input" bind:value={kunciAsal} onchange={periksa}>
        {#each asal as p (p.kunci)}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </label>
  {/if}

  {#if gagal}
    <div class="alert-error">{gagal}</div>
  {:else if !asal.length}
    <div class="card pusat info">
      Belum ada rekam atau tag sebagai titik awal. Tekan "Geser anggaran" di halaman <a href="/anggaran" class="tautan">Anggaran</a>; isi anggaran sekarang otomatis direkam sebagai titik awalnya.
    </div>
  {:else if hasil}
    <!-- Kesimpulan -->
    <div class="card kesimpulan" class:apbd={hasil.mengubah_apbd}>
      <h3>{judul}</h3>
      {#if hasil.geser.length}
        <div class="kecil">
          {hasil.nilai_geser ? `Bergeser ${formatRp(hasil.nilai_geser)}. ` : ""}{#if Math.abs(hasil.total_b - hasil.total_a) >= 1}Total anggaran {hasil.total_b > hasil.total_a ? "bertambah" : "berkurang"} {formatRp(Math.abs(hasil.total_b - hasil.total_a))} menjadi {formatRp(hasil.total_b)}.{:else}Total anggaran tetap {formatRp(hasil.total_b)}.{/if}
        </div>
        <table>
          <tbody>
            {#each hasil.penyetuju as p (p.pejabat)}
              <tr>
                <th scope="row">{PEJABAT[p.pejabat].nama}</th>
                <td>
                  {#each hasil.geser.filter(g => p.jenis.includes(g.nama)) as g (g.jenis)}
                    <div>{g.nama}{g.jenis === "total_berubah" || !g.nilai ? "" : ` ${formatRp(g.nilai)}`}</div>
                  {/each}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if hasil.mengubah_apbd && !tercatat}
          <p class="info">
            Bisa dilakukan di luar Perubahan APBD hanya dalam kondisi tertentu, yaitu mendesak atau ada perubahan prioritas pembangunan,
            dengan ketetapan Kepala Daerah dan pemberitahuan kepada pimpinan DPRD.
          </p>
        {/if}
        <p class="kecil">Permendagri 77/2020, Lampiran, hlm. 332–334. Perubahan DPA-nya disetujui Sekretaris Daerah dan disahkan PPKD.</p>
      {:else if !tercatat}
        {#if ujiCoba}
          <p class="info">Uji coba ini belum menggeser apa pun. Ubah volume, harga, atau itemnya, lalu kembali ke sini.</p>
          <button class="btn btn-primary" style="margin-top:10px;" disabled={sibuk} onclick={() => ubahIsi(ujiCoba.id)}>Ubah isi uji coba</button>
        {:else}
          <p class="info">Tekan "Geser anggaran" di halaman <a href="/anggaran" class="tautan">Anggaran</a> untuk mulai menggeser.</p>
        {/if}
      {/if}
      {#if tercatat}
        <p class="info">Sudah dicatat: {barisDasar(tercatat).join("; ")}.</p>
      {/if}
    </div>

    {#if hasil.benturan.length && !tercatat}
      <div class="card kesimpulan benturan">
        <h3>{hasil.benturan.length} item sudah terealisasi lebih besar dari anggaran barunya</h3>
        {#each hasil.benturan as b}
          <div class="item">
            <span class="nama">{b.item}<span class="kecil blok">{b.sub_kegiatan}</span></span>
            <span class="angka">realisasi {formatRp(b.realisasi)}<span class="kecil blok">anggaran baru {formatRp(b.anggaran)}</span></span>
          </div>
        {/each}
      </div>
    {/if}

    <!-- Rincian per sub kegiatan -->
    {#each hasil.sub_kegiatan as s (s.kode)}
      {@const tetap = s.rekening.filter(r => r.selisih === 0)}
      <div class="card sub">
        <div class="kepala">
          <div class="nama">
            <JalurKegiatan kode={s.kode} />
            <span class="kecil blok">{s.kode}</span>
            <strong>{s.uraian}</strong>
            <span class="kecil blok">{s.geser.map(g => g.nama).join(", ")}</span>
          </div>
          <div class="angka">
            {s.selisih ? tanda(s.selisih) : "Total tetap"}
            <span class="kecil blok">{s.selisih ? `${formatRp(s.a)} → ${formatRp(s.b)}` : formatRp(s.b)}</span>
            {#if Math.abs(s.pagu - s.b) >= 1}<span class="kecil blok peringatan">pagu tercatat {formatRp(s.pagu)}</span>{/if}
          </div>
        </div>
        {#if s.rekening.some(r => r.selisih !== 0)}
          <div class="dua">
            {@render kelompok("Berkurang", s.rekening.filter(r => r.selisih < 0))}
            {@render kelompok("Bertambah", s.rekening.filter(r => r.selisih > 0))}
          </div>
        {/if}
        {#if tetap.length}
          <div class="satu">{@render kelompok("Isinya berubah, jumlah rekeningnya tetap", tetap)}</div>
        {/if}
      </div>
    {/each}

    <!-- Langkah berikutnya -->
    {#if hasil.geser.length && !tercatat}
      <div class="card kaki">
        <div class="info">
          {#if ujiCoba}
            Sudah disahkan? Terapkan dulu uji coba ini ke anggaran utama, lalu catat.
          {:else if !resmi}
            Ini masih perkiraan karena belum ada tag DPA.
          {:else if !asalResmi}
            Pergeseran resmi dihitung dari {resmi.nama}.
          {:else if hasil.mengubah_apbd}
            Catat hanya kalau sudah ada ketetapan Kepala Daerah. Kalau menunggu Perubahan APBD, nanti diberi tag DPPA.
          {:else}
            Sudah disahkan PPKD? Catat supaya masuk riwayat resmi.
          {/if}
        </div>
        <button class="btn btn-ghost" disabled={sibuk} onclick={ekspor}>Ekspor Excel</button>
        <button class="btn btn-ghost" disabled={sibuk} onclick={() => ubahIsi(ujiCoba?.id ?? null)}>Ubah isi</button>
        {#if ujiCoba}
          <a class="btn btn-primary" href="/anggaran/uji-coba/terapkan?id={ujiCoba.id}&ke=pergeseran">Terapkan ke anggaran utama</a>
        {:else if resmi && !asalResmi}
          <button class="btn btn-primary" onclick={() => { kunciAsal = `p${resmi!.id}`; periksa(); }}>Bandingkan dengan {resmi.nama}</button>
        {:else if resmi}
          <button class="btn btn-primary" onclick={() => mencatat = true}>Catat {urutan.nama}</button>
        {/if}
      </div>
    {/if}
  {/if}

  {#if mencatat && hasil}
    <CatatPergeseran
      {anggaranId} baru={{ jenis: urutan.jenis, nama: urutan.nama, penyetuju: hasil.penyetuju }}
      onclose={() => mencatat = false}
      onselesai={() => goto("/anggaran")}
    />
  {/if}
{/if}

<style>
  .info { font-size: 13px; color: var(--text-2); }
  .kecil { font-size:12px; font-weight: 400; color: var(--text-2); }
  .blok { display: block; }
  .tautan { color: var(--accent); }
  .pusat { padding: 32px; text-align: center; }
  .asal { display: block; max-width: 480px; margin-bottom: 16px; font-size: 12px; color: var(--text-2); }
  .kesimpulan { padding: 16px; margin-bottom: 16px; }
  .kesimpulan h3 { font-size: 17px; }
  .kesimpulan p { margin-top: 10px; }
  .apbd { border-color: var(--warning); }
  .benturan { border-color: var(--danger); }
  .benturan h3 { font-size: 14px; }
  table { margin-top: 12px; font-size: 13px; border-collapse: collapse; }
  th { text-align: left; font-weight: 600; padding: 4px 24px 4px 0; vertical-align: top; }
  td { padding: 4px 0; font-variant-numeric: tabular-nums; }
  .sub { margin-bottom: 12px; overflow: hidden; font-size: 13px; }
  .kepala { display: flex; justify-content: space-between; gap: 16px; padding: 12px 16px; background: var(--surface-2); }
  .dua { display: grid; grid-template-columns: 1fr 1fr; }
  .dua > :global(.kolom + .kolom) { border-left: 1px solid var(--border); }
  .satu { border-top: 1px solid var(--border); }
  .kolom { padding: 12px 16px; min-width: 0; }
  .kosong { padding: 6px 0; color: var(--text-2); }
  details { padding: 6px 0; }
  summary, .item { display: flex; justify-content: space-between; gap: 12px; }
  summary { cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  summary .nama::before { content: "▸ "; color: var(--text-2); }
  details[open] summary .nama::before { content: "▾ "; }
  .item { padding: 6px 0 0 14px; font-size: 12px; }
  .nama { min-width: 0; overflow-wrap: anywhere; }
  .angka { text-align: right; white-space: nowrap; font-weight: 600; font-variant-numeric: tabular-nums; }
  .peringatan { color: var(--warning); }
  .kaki { position: sticky; bottom: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 12px 16px; box-shadow: 0 -6px 16px #0003; }
  .kaki .info { flex: 1; min-width: 200px; }
</style>
