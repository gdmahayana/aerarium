<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { tulisAngka } from "$lib/angka";
  import { formatRp } from "$lib/format";
  import { toast } from "$lib/stores/toast";
  import { hargaUsulan, hasilKertas, kunciKode, kurangKertas, NAMA_DASAR, pisahKelompok, saranDasar, type BarisUsulan, type Dasar, type HargaResmi, type Usulan } from "$lib/usulan";
  import InputRupiah from "./InputRupiah.svelte";
  import Modal from "./Modal.svelte";

  /** Dasar harga satu item usulan, beserta pertanyaan untuk menentukannya. */
  let { baris = $bindable(), usulan = $bindable(), tahunId, namaKelompok, onubah }:
    { baris: BarisUsulan; usulan: Usulan; tahunId: number; namaKelompok: (kode: string) => string; onubah: () => void } = $props();

  // Bunyi Lampiran I huruf B Perbup Karangasem 18/2025, tanpa kata pengantarnya
  const ALASAN = "Uraian rincian belanja tidak dapat diprediksi harga pasarnya serta kesulitan dalam merinci";

  let terbuka = $state(false);
  let bertanya = $state(false);
  let langkah = $state(1);
  let resmi = $state<HargaResmi[]>([]);

  const k = $derived(baris.kertas_kerja);
  const hasil = $derived(hasilKertas(baris, usulan));
  const kurang = $derived(kurangKertas(baris, usulan));
  const saran = $derived(saranDasar(baris));
  const kelompok = $derived(pisahKelompok(baris.kode, resmi));
  const daftarHarga = (daftar: HargaResmi[]) => [...new Set(daftar.map(h => h.harga))].map(formatRp).join(", ");
  const cukup = $derived(!!baris.harga && kelompok.sama.some(h => baris.harga! <= h.harga + 0.005));
  const perjalanan = $derived(kunciKode(baris.rekening).startsWith("5.1.2.4."));

  const teks = (n: number | null) => n === null ? "" : String(n);
  const angka = (s: string) => s === "" ? null : Number(s);

  function pilih(dasar: Dasar) {
    k.dasar = dasar;
    if (dasar === "gelondongan" && !k.cara) k.cara = "realisasi";
    if (dasar === "tarif" && k.faktor.length === 0) k.faktor = [
      { uraian: "Tarif", nilai: null, persen: true }, { uraian: "Dasar pengenaan", nilai: null, persen: false }, { uraian: "Jumlah orang atau unit", nilai: null, persen: false },
    ];
    bertanya = false;
    terbuka = true;
    onubah();
  }

  async function tanya() {
    try {
      resmi = await invoke<HargaResmi[]>("get_harga_resmi", { tahunAnggaranId: tahunId, uraian: baris.uraian, spesifikasi: baris.spesifikasi, satuan: baris.satuan });
      langkah = resmi.length ? 1 : 2;
      bertanya = true;
    } catch (e) { toast.error(String(e)); }
  }

  function gantiCara(cara: typeof k.cara) {
    k.cara = cara;
    if (cara === "hitungan" && k.faktor.length === 0) tambahFaktor();
    onubah();
  }
  function tambahFaktor() { k.faktor.push({ uraian: "", nilai: null, persen: false }); onubah(); }
</script>

<div class="kertas">
  <div class="ringkas">
    <span class="redup">Dasar harga:</span>
    <strong>{NAMA_DASAR[k.dasar]}</strong>
    {#if k.dasar && kurang.length}<span class="kurang">{kurang.join(", ")}</span>
    {:else if k.dasar}<span class="lengkap">lengkap</span>{/if}
    <span style="flex:1;"></span>
    <button type="button" class="tautan" onclick={tanya}>{k.dasar ? "Tentukan ulang" : "Bantu tentukan"}</button>
    {#if k.dasar}<button type="button" class="tautan" aria-expanded={terbuka} onclick={() => terbuka = !terbuka}>{terbuka ? "Tutup kertas kerja" : "Buka kertas kerja"}</button>{/if}
  </div>

  {#if terbuka && k.dasar}
    {#if k.dasar === "survei"}
      <div class="survei">
        {#each k.survei as s, n}
          <div class="penyedia">
            <span class="judul">Penyedia {n + 1}</span>
            <InputRupiah aria-label="Harga penyedia {n + 1}" placeholder="Harga" bind:value={() => teks(s.harga), v => s.harga = angka(v)} />
            <input class="input" aria-label="Nama atau tautan penyedia {n + 1}" placeholder="Nama toko atau tautan katalog" bind:value={s.sumber} title={s.sumber} />
          </div>
        {/each}
      </div>
      <div class="isian">
        <label style="flex:0 0 110px;"><span>TKDN (%)</span><input class="input" bind:value={k.tkdn} /></label>
        <label style="flex:0 0 150px;"><span>Pengali justifikasi</span><InputRupiah awalan="×" bind:value={() => String(usulan.justifikasi), v => usulan.justifikasi = Number(v) || 1} /></label>
        <label style="flex:0 0 150px;"><span>Pengali inflasi</span><InputRupiah awalan="×" bind:value={() => String(usulan.inflasi), v => usulan.inflasi = Number(v) || 1} /></label>
        <span class="redup" style="padding-bottom:9px;">Kedua pengali berlaku untuk seluruh usulan ini.</span>
      </div>
    {:else}
      {#if k.dasar === "gelondongan"}
        <label class="penuh"><span>Alasan tidak dirinci
          {#if !k.ketentuan.trim()}<button type="button" class="tautan" onclick={() => { k.ketentuan = ALASAN; onubah(); }}>Pakai bunyi Perbup 18/2025</button>{/if}
        </span><textarea class="input" rows="2" bind:value={k.ketentuan}></textarea></label>
        {#if perjalanan}<p class="kurang">Perbup 18/2025 sudah memuat tarif satuan perjalanan dinas, misalnya uang harian. Cek dulu apakah tarif itu bisa dipakai.</p>{/if}
        <div class="cara" role="radiogroup" aria-label="Asal angka">
          <span class="redup">Angkanya dari</span>
          {#each [["realisasi", "Realisasi tahun lalu"], ["hitungan", "Hitungan"], ["penjelasan", "Penjelasan"]] as [id, nama]}
            <label><input type="radio" name="cara-{baris.unik}" checked={(k.cara || "hitungan") === id} onchange={() => gantiCara(id as typeof k.cara)} /> {nama}</label>
          {/each}
        </div>
      {:else}
        <label class="penuh"><span>Peraturan yang menetapkan tarifnya</span><textarea class="input" rows="2" bind:value={k.ketentuan} placeholder="Nama, nomor, tahun, dan pasalnya"></textarea></label>
      {/if}

      {#if k.dasar === "gelondongan" && k.cara === "realisasi"}
        <div class="isian">
          <label style="flex:0 0 110px;"><span>Tahun</span><input class="input" inputmode="numeric" bind:value={k.realisasi_tahun} /></label>
          <label style="flex:0 0 220px;"><span>Realisasi</span><InputRupiah bind:value={() => teks(k.realisasi), v => k.realisasi = angka(v)} /></label>
          <label style="flex:0 0 190px;"><span>Perkiraan kenaikan (%)</span><InputRupiah awalan="+" bind:value={() => teks(k.kenaikan), v => k.kenaikan = angka(v)} /></label>
        </div>
      {:else if k.dasar === "gelondongan" && k.cara === "penjelasan"}
        <label class="penuh"><span>Penjelasan angkanya</span><textarea class="input" rows="2" bind:value={k.penjelasan}></textarea></label>
      {:else}
        {#each k.faktor as f, n}
          <div class="faktor">
            <span class="redup kali">{n ? "×" : ""}</span>
            <input class="input" style="flex:1;" aria-label="Komponen {n + 1}" placeholder="mis. Jumlah orang" bind:value={f.uraian} />
            <div style="width:200px;"><InputRupiah awalan="" aria-label="Nilai komponen {n + 1}" bind:value={() => teks(f.nilai), v => f.nilai = angka(v)} /></div>
            <label class="persen"><input type="checkbox" bind:checked={f.persen} onchange={onubah} /> persen</label>
            <button type="button" class="tautan" aria-label="Hapus komponen {n + 1}" onclick={() => { k.faktor.splice(n, 1); onubah(); }}>Hapus</button>
          </div>
        {/each}
        <button type="button" class="tautan" style="margin:8px 0 0 24px;" onclick={tambahFaktor}>+ Komponen</button>
      {/if}
    {/if}

    {#if hasil !== null}
      {@const usul = hargaUsulan(baris, hasil)}
      <div class="hasil">
        <span>Hasil hitungan <strong>Rp {tulisAngka(Math.round(hasil * 100) / 100)}</strong></span>
        {#if baris.harga !== usul}
          <button type="button" class="btn btn-secondary" onclick={() => { baris.harga = usul; onubah(); }}>Pakai {formatRp(usul)}</button>
        {:else}<span class="lengkap">sudah dipakai sebagai harga usulan</span>{/if}
      </div>
    {/if}
  {/if}
</div>

<Modal open={bertanya} judul="Perlu kertas kerja apa?" lebar={600} onclose={() => bertanya = false}>
  <p class="redup" style="margin-bottom:14px;">{baris.uraian || "Item baru"}</p>
  {#if langkah === 1}
    {#if !kelompok.sama.length}
      <p class="tanya">Item ini sudah ada di SHS resmi, tetapi di kelompok aset lain.</p>
      <p class="ket">Di SHS resmi: {[...new Set(kelompok.lain.map(h => h.kelompok))].map(namaKelompok).join(", ")}, harga {daftarHarga(kelompok.lain)}. Di usulan ini: {namaKelompok(baris.kode)}.</p>
      <p class="ket">Kalau kelompok di SHS resmi memang salah, lanjutkan usulannya. Kalau sudah benar, ganti kelompok di usulan ini.</p>
      <div class="jawab">
        <button class="btn btn-primary" onclick={() => langkah = 2}>Lanjutkan usulan</button>
        <button class="btn btn-ghost" onclick={() => bertanya = false}>Tutup</button>
      </div>
    {:else}
      <p class="tanya">Item ini sudah ada di SHS resmi dengan harga {daftarHarga(kelompok.sama)}.</p>
      {#if cukup}
        <p class="ket">Harga yang Anda butuhkan ({formatRp(baris.harga!)}) tidak melebihi harga itu, jadi tidak perlu diusulkan. Pakai SHS resminya di rincian.</p>
        <div class="jawab">
          <button class="btn btn-primary" onclick={() => bertanya = false}>Mengerti</button>
          <button class="btn btn-ghost" onclick={() => langkah = 2}>Tetap usulkan</button>
        </div>
      {:else}
        <p class="ket">Kalau harga itu tidak cukup lagi, yang diajukan adalah perubahan harga (Perbup 18/2025 Pasal 6).</p>
        <div class="jawab"><button class="btn btn-primary" onclick={() => langkah = 2}>Lanjut</button></div>
      {/if}
    {/if}
  {:else if langkah === 2}
    <p class="tanya">Apakah tarifnya sudah ditetapkan peraturan?</p>
    <p class="ket">Contohnya iuran BPJS. Harganya cukup dihitung dari tarif dikali jumlahnya.</p>
    <div class="jawab">
      <button class="btn btn-secondary" onclick={() => pilih("tarif")}>Ya, ada peraturannya</button>
      <button class="btn btn-secondary" onclick={() => langkah = 3}>Tidak</button>
    </div>
  {:else}
    <p class="tanya">Apakah barang atau jasanya jelas, dan harganya bisa ditanyakan ke 3 penyedia?</p>
    <p class="ket">Contohnya rompi atau printer: ya. BBM setahun, listrik, dan perjalanan dinas: sulit dirinci, jadi tidak.</p>
    <div class="jawab">
      <button class="btn btn-secondary" onclick={() => pilih("survei")}>Ya, buat survei 3 penyedia</button>
      <button class="btn btn-secondary" onclick={() => pilih("gelondongan")}>Tidak, pakai gelondongan</button>
    </div>
  {/if}
  {#if saran && langkah > 1}<p class="saran">Saran untuk rekening ini: <strong>{NAMA_DASAR[saran.dasar]}</strong>, karena {saran.alasan}. <button type="button" class="tautan" onclick={() => pilih(saran.dasar)}>Pakai saran</button></p>{/if}
  {#if langkah > 1}<p class="ket" style="margin-top:12px;">Perbup 18/2025 Pasal 4 meminta survei 3 penyedia dan tidak menulis pengecualian. Tarif dan gelondongan tanpa survei mengikuti kebiasaan, jadi Tim bisa saja tetap memintanya.</p>{/if}
</Modal>

<style>
  .kertas { margin: 12px 0 0 32px; padding-top: 10px; border-top: 1px solid var(--border); font-size: 12px; }
  .ringkas, .hasil, .cara, .faktor { display: flex; align-items: center; gap: 10px; }
  .redup { color: var(--text-2); }
  .kurang { color: var(--warning); }
  .lengkap { color: var(--success); }
  .tautan { background: none; border: none; padding: 0; font: inherit; font-size: 12px; color: var(--accent); cursor: pointer; }
  .survei { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-top: 12px; }
  .penyedia { display: grid; gap: 6px; min-width: 0; }
  .judul, label > span { display: block; color: var(--text-2); }
  .isian { display: flex; gap: 12px; align-items: flex-end; margin-top: 12px; }
  .isian label > span, .penuh > span { margin-bottom: 4px; }
  .penuh { display: block; margin-top: 12px; }
  .penuh .tautan { margin-left: 8px; }
  textarea { display: block; resize: vertical; line-height: 1.45; }
  p.kurang { margin-top: 8px; }
  .cara { margin-top: 12px; gap: 16px; }
  .cara label, .persen { display: flex; align-items: center; gap: 6px; }
  .faktor { margin-top: 8px; }
  .kali { width: 14px; text-align: center; }
  .hasil { margin-top: 14px; padding: 10px 12px; border-radius: 6px; background: var(--surface-2); font-size: 13px; }
  .tanya { font-size: 15px; font-weight: 600; }
  .ket { margin-top: 6px; font-size: 12px; color: var(--text-2); }
  .jawab { display: flex; gap: 10px; margin-top: 16px; }
  .saran { margin-top: 16px; padding-top: 12px; border-top: 1px solid var(--border); font-size: 13px; }
</style>
