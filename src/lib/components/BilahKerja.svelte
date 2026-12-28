<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { untrack } from "svelte";
  import { toast } from "$lib/stores/toast";
  import Modal from "./Modal.svelte";
  import {
    adaDpa, kabariHasilMuat, segarkanUjiCobaAktif, ujiCobaAktif,
    type HasilMuat, type RuangKerja, type UjiCoba,
  } from "$lib/stores/ruang-kerja";

  /** Dipanggil saat isi ruang kerja diganti dan halaman yang terbuka harus dimuat ulang */
  let { onganti }: { onganti: () => void } = $props();

  let anggaranId = $state<number | null>(null);
  let ujiCoba = $state<UjiCoba[]>([]);
  let mengisi = $state<"rekam" | "baru" | null>(null);
  let teks = $state("");
  let sibuk = $state(false);

  const MUAT_SETELAH_REKAM = ["/anggaran", "/anggaran/uji-coba"];

  // Tahun dan uji coba juga bisa berubah dari halaman lain, jadi daftarnya mengikuti
  $effect(() => {
    $page.url.pathname; $ujiCobaAktif;
    untrack(() => muat().catch(console.error));
  });

  async function muat() {
    const t = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
    if (!t) { anggaranId = null; return; }
    const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id });
    ujiCoba = (await invoke<RuangKerja>("get_ruang_kerja", { anggaranId: id })).uji_coba;
    anggaranId = id;
  }

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const daftarKode = async () =>
    (await invoke<{ anggaran_sub_kegiatan_id: number; kode: string }[]>("get_ringkasan_sub_kegiatan", { anggaranId }))
      .map(r => ({ id: r.anggaran_sub_kegiatan_id, kode: r.kode }));

  /** Ganti isi ruang kerja, lalu buka lagi sub kegiatan yang sama. Id-nya bisa berbeda di isi yang baru. */
  async function gantiIsi(aksi: () => Promise<void>) {
    const subId = Number($page.params.sid);
    const kode = subId ? (await daftarKode()).find(s => s.id === subId)?.kode : undefined;
    await aksi();
    await segarkanUjiCobaAktif();
    await muat();
    if (!subId) return onganti();
    const tujuan = (await daftarKode()).find(s => s.kode === kode)?.id;
    if (tujuan === subId) return onganti();
    if (!tujuan) toast.warning("Sub kegiatan tadi tidak ada di sini, jadi daftarnya yang dibuka.");
    await goto(tujuan ? `/anggaran/sub/${tujuan}` : "/anggaran/sub", { replaceState: true });
  }

  function pilih(e: Event & { currentTarget: HTMLSelectElement }) {
    const nilai = e.currentTarget.value;
    // Pilihan baru dianggap berlaku setelah isinya benar-benar berganti
    e.currentTarget.value = String($ujiCobaAktif?.id ?? "");
    if (nilai === "baru") return buka("baru");
    const u = ujiCoba.find(u => String(u.id) === nilai) ?? null;
    jalankan(() => gantiIsi(async () => {
      const hasil = await invoke<HasilMuat>("pindah_uji_coba", { anggaranId, ujiCobaId: u?.id ?? null });
      kabariHasilMuat(u ? `Sekarang mengisi uji coba "${u.nama}"` : "Kembali ke anggaran utama", hasil);
    }));
  }

  function buka(apa: "rekam" | "baru") {
    mengisi = apa;
    teks = "";
  }

  const simpan = () => jalankan(async () => {
    if (mengisi === "rekam") {
      await invoke("rekam", { anggaranId, pesan: teks.trim() || null });
      toast.success("Isi anggaran direkam");
      // Halaman yang menampilkan daftar rekam ikut diperbarui
      if (MUAT_SETELAH_REKAM.includes($page.url.pathname)) onganti();
    } else {
      const nama = teks.trim();
      await gantiIsi(async () => {
        await invoke("buat_uji_coba", { anggaranId, nama, dariRekamId: null });
        toast.success(`Uji coba "${nama}" dibuat. Anggaran utama tidak ikut berubah.`);
      });
    }
    mengisi = null;
  });
</script>

{#if anggaranId !== null}
  <div class="bilah" class:uji={$ujiCobaAktif}>
    <label for="sedang-mengisi">Sedang mengisi</label>
    <select id="sedang-mengisi" class="input sidebar-tahun" value={String($ujiCobaAktif?.id ?? "")} onchange={pilih} disabled={sibuk}
      title={$ujiCobaAktif ? "Uji coba. Anggaran utama tidak ikut berubah" : "Anggaran utama"}>
      <option value="">Anggaran utama</option>
      {#each ujiCoba as u (u.id)}<option value={String(u.id)}>Uji coba: {u.nama}</option>{/each}
      <option value="baru">+ Uji coba baru...</option>
    </select>
    <div class="aksi">
      <button disabled={sibuk} onclick={() => buka("rekam")} title="Simpan salinan isi sekarang supaya bisa kembali ke sini">Rekam</button>
      {#if $ujiCobaAktif}
        <a href="/anggaran/uji-coba/terapkan?id={$ujiCobaAktif.id}">Terapkan ke utama</a>
        {#if $adaDpa}<a href="/anggaran/pergeseran">Cek pergeseran</a>{/if}
      {/if}
    </div>
  </div>
{/if}

<Modal open={mengisi !== null} judul={mengisi === "rekam" ? "Rekam isi anggaran" : "Uji coba baru"} lebar={480} onclose={() => mengisi = null}>
  <form onsubmit={(e) => { e.preventDefault(); simpan(); }}>
    <p>
      {#if mengisi === "rekam"}Menyimpan salinan penuh {$ujiCobaAktif ? `uji coba "${$ujiCobaAktif.nama}"` : "anggaran utama"} saat ini.
      {:else}Disalin dari isi yang sedang dibuka. Anggaran utama tidak ikut berubah.{/if}
    </p>
    <input class="input" bind:value={teks} disabled={sibuk}
      aria-label={mengisi === "rekam" ? "Catatan rekam" : "Nama uji coba baru"}
      placeholder={mengisi === "rekam" ? "Catatan, misalnya: honorarium dikurangi (boleh kosong)" : "Nama, misalnya: perjalanan dinas −10%"} />
    <div class="tombol">
      <button type="button" class="btn btn-ghost" disabled={sibuk} onclick={() => mengisi = null}>Batal</button>
      <button class="btn btn-primary" disabled={sibuk || (mengisi === "baru" && !teks.trim())}>{mengisi === "rekam" ? "Rekam" : "Buat uji coba"}</button>
    </div>
  </form>
</Modal>

<style>
  .bilah { margin: 0 12px; padding: 10px 12px; border: 1px solid var(--border); border-radius: 8px; }
  /* Bilah samping gelap di kedua tema, jadi warnanya tidak ikut --warning tema terang */
  .bilah.uji { border-color: #fbbf24; background: #fbbf2414; }
  label { display: block; margin-bottom: 4px; font-size: 12px; color: var(--text-3); }
  select { padding: 5px 26px 5px 10px; font-size: 13px; font-weight: 600; text-overflow: ellipsis; }
  .aksi { display: flex; flex-wrap: wrap; gap: 2px 14px; margin-top: 6px; }
  .aksi button, .aksi a { padding: 2px 0; border: none; background: none; color: var(--accent); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
  .aksi button:hover, .aksi a:hover { text-decoration: underline; }
  form p { margin-bottom: 12px; font-size: 13px; color: var(--text-2); }
  .tombol { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
