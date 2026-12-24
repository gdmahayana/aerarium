<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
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

  onMount(() => { muat().catch(e => toast.error(String(e))); });

  async function muat() {
    const t = (await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
    if (!t) return;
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
    mengisi = mengisi === apa ? null : apa;
    teks = "";
  }

  const simpan = () => jalankan(async () => {
    if (mengisi === "rekam") {
      await invoke("rekam", { anggaranId, pesan: teks.trim() || null });
      toast.success("Isi anggaran direkam");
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
    <select id="sedang-mengisi" class="input" value={String($ujiCobaAktif?.id ?? "")} onchange={pilih} disabled={sibuk}>
      <option value="">Anggaran utama</option>
      {#each ujiCoba as u (u.id)}<option value={String(u.id)}>Uji coba: {u.nama}</option>{/each}
      <option value="baru">+ Uji coba baru...</option>
    </select>
    <span class="ket">{$ujiCobaAktif ? "Anggaran utama tidak ikut berubah" : ""}</span>
    {#if $ujiCobaAktif}
      {#if $adaDpa}<a href="/anggaran/pergeseran" class="btn btn-ghost">Cek pergeseran</a>{/if}
      <a href="/anggaran/uji-coba/terapkan?id={$ujiCobaAktif.id}" class="btn btn-ghost">Terapkan ke utama</a>
    {/if}
    <button class="btn btn-ghost" disabled={sibuk} aria-expanded={mengisi === "rekam"} onclick={() => buka("rekam")}>Rekam</button>

    {#if mengisi}
      <form onsubmit={(e) => { e.preventDefault(); simpan(); }}>
        {#key mengisi}
          <!-- svelte-ignore a11y_autofocus -->
          <input class="input" autofocus bind:value={teks} disabled={sibuk}
            onkeydown={(e) => { if (e.key === "Escape") mengisi = null; }}
            aria-label={mengisi === "rekam" ? "Catatan rekam" : "Nama uji coba baru"}
            placeholder={mengisi === "rekam" ? "Catatan, misalnya: honorarium dikurangi (boleh kosong)" : "Nama uji coba, misalnya: perjalanan dinas −10%"} />
        {/key}
        <button class="btn btn-primary" disabled={sibuk || (mengisi === "baru" && !teks.trim())}>{mengisi === "rekam" ? "Simpan rekam" : "Buat uji coba"}</button>
        <button type="button" class="btn btn-ghost" disabled={sibuk} onclick={() => mengisi = null}>Batal</button>
      </form>
    {/if}
  </div>
{/if}

<style>
  .bilah {
    /* <main> berjarak dalam 32px. Ringkasan di halaman rincian menempel tepat di bawah bilah ini */
    position: sticky; top: -32px; z-index: 15; min-height: 54px;
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    margin-bottom: 20px; padding: 8px 12px; font-size: 12px;
    border: 1px solid var(--border); border-radius: 8px; background: var(--surface);
  }
  .bilah.uji { border-color: var(--warning); }
  label { color: var(--text-2); }
  select { width: auto; max-width: 360px; font-size: 13px; font-weight: 600; }
  .ket { flex: 1; color: var(--text-2); }
  .btn { font-size: 12px; }
  form { display: flex; gap: 8px; flex-basis: 100%; }
  form .input { flex: 1; }
</style>
