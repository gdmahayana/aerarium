<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { goto } from "$app/navigation";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import { kabariHasilMuat, type HasilMuat, type RuangKerja, type UjiCoba } from "$lib/stores/ruang-kerja";
  import { kasPerluDikerjakan, type AnggaranKas } from "$lib/kas";
  import { urutanPergeseran, type Penetapan } from "$lib/tag";

  let { anggaranId, ruang, penetapan }: { anggaranId: number; ruang: RuangKerja; penetapan: Penetapan[] } = $props();

  const TAMPIL = 3;

  /** Pergeseran di anggaran utama yang belum dicatat */
  let belumDicatat = $state<{ nilai_geser: number; geser: unknown[] } | null>(null);
  /** Yang masih perlu dikerjakan di anggaran kas setelah ada DPA */
  let kas = $state<string | null>(null);
  let menggeser = $state(false);
  let nama = $state("");
  let sibuk = $state(false);

  let urutan = $derived(urutanPergeseran(penetapan));
  let aktif = $derived(ruang.uji_coba.find(u => u.id === ruang.uji_coba_aktif_id) ?? null);
  let lain = $derived(ruang.uji_coba.filter(u => u.id !== aktif?.id).toSorted((a, b) => b.updated_at.localeCompare(a.updated_at)));
  let sisa = $derived(ruang.utama.total_pagu - ruang.utama.total_rincian);
  let bedaUtama = $derived(aktif ? aktif.ringkasan.total_rincian - ruang.utama.total_rincian : 0);
  let kosong = $derived((aktif?.ringkasan ?? ruang.utama).jumlah_sub_kegiatan === 0);

  $effect(() => {
    const resmi = urutan.resmi;
    belumDicatat = null;
    if (!resmi?.sampai_item) return;
    let batal = false;
    invoke<{ nilai_geser: number; geser: unknown[] }>("periksa_pergeseran", {
      a: { jenis: "penetapan", id: resmi.id }, b: { jenis: "utama", anggaran_id: anggaranId },
    }).then(h => { if (!batal && h.geser.length) belumDicatat = h; }, e => toast.error(String(e)));
    return () => { batal = true; };
  });

  $effect(() => {
    kas = null;
    if (!urutan.resmi?.sampai_item) return;
    let batal = false;
    invoke<AnggaranKas>("get_anggaran_kas", { anggaranId })
      .then(k => { if (!batal) kas = kasPerluDikerjakan(k); }, e => toast.error(String(e)));
    return () => { batal = true; };
  });

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); await goto("/anggaran/sub"); }
    catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const mulaiGeser = () => jalankan(async () => {
    await invoke("buat_uji_coba", { anggaranId, nama, dariRekamId: urutan.resmi?.rekam_id ?? null });
    toast.success(`Uji coba "${nama.trim()}" siap digeser`);
  });

  const lanjutkan = (u: UjiCoba) => jalankan(async () => {
    kabariHasilMuat(`Melanjutkan uji coba "${u.nama}"`, await invoke<HasilMuat>("pindah_uji_coba", { anggaranId, ujiCobaId: u.id }));
  });
</script>

{#snippet geser(utama: boolean)}
  <button class="btn {utama ? 'btn-primary' : 'btn-ghost'}" onclick={() => menggeser = !menggeser} aria-expanded={menggeser}>Geser anggaran</button>
{/snippet}

<section class="card" class:uji={aktif}>
  <div class="kecil">Langkah berikutnya</div>

  {#if aktif}
    <h3>Lanjutkan {aktif.nama}</h3>
    <p>
      Ini uji coba, jadi anggaran utama tidak ikut berubah.
      Total rinciannya {Math.abs(bedaUtama) < 0.5 ? "sama dengan" : `${formatRp(Math.abs(bedaUtama))} ${bedaUtama > 0 ? "di atas" : "di bawah"}`} anggaran utama.
      Kalau sudah final, terapkan ke anggaran utama.
    </p>
    <div class="aksi">
      <a class="btn btn-primary" href="/anggaran/sub">Lanjutkan uji coba</a>
      <a class="btn btn-ghost" href="/anggaran/bandingkan?a=utama">Bandingkan dengan utama</a>
      {#if urutan.resmi}
        <a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=u{aktif.id}">Cek pergeseran</a>
        {@render geser(false)}
      {/if}
      <a class="btn btn-ghost" href="/anggaran/uji-coba/terapkan?id={aktif.id}">Terapkan ke utama</a>
      <a class="tautan" href="/anggaran/uji-coba">Ganti uji coba atau kembali ke utama</a>
    </div>
  {:else if kosong}
    <h3>Isi sub kegiatan dan pagu</h3>
    <p>Anggaran tahun ini masih kosong. Tambahkan sub kegiatan beserta pagunya, lalu susun rincian belanjanya.</p>
    <div class="aksi"><a class="btn btn-primary" href="/anggaran/sub">Isi sub kegiatan</a></div>
  {:else if urutan.resmi}
    <h3>{belumDicatat ? `Catat ${urutan.nama}` : "Geser anggaran bila diperlukan"}</h3>
    <p>
      {#if belumDicatat}
        Anggaran utama sudah berbeda dari {urutan.resmi.nama}{belumDicatat.nilai_geser ? `, bergeser ${formatRp(belumDicatat.nilai_geser)}` : ""}. Periksa penyetujunya, lalu catat setelah disahkan.
      {:else}
        Anggaran utama sama dengan {urutan.resmi.nama}. Pergeseran dicoba dulu sebagai uji coba, baru dicatat setelah disahkan.
      {/if}
    </p>
    <div class="aksi">
      {#if belumDicatat}<a class="btn btn-primary" href="/anggaran/pergeseran?lihat=utama">Periksa dan catat</a>{/if}
      {@render geser(!belumDicatat)}
      <a class="btn btn-ghost" href="/anggaran/sub">Buka rincian belanja</a>
      <a class="btn btn-ghost" href="/anggaran/bandingkan">Bandingkan</a>
    </div>
  {:else}
    <h3>{sisa >= 1 ? "Lengkapi rincian belanja" : sisa <= -1 ? "Sesuaikan rincian dengan pagu" : "Periksa rincian belanja"}</h3>
    <p>
      {#if sisa >= 1}Masih ada {formatRp(sisa)} pagu yang belum dirinci.
      {:else if sisa <= -1}Total rincian melebihi pagu {formatRp(-sisa)}.
      {:else}Total rincian sudah sama dengan pagu.{/if}
      Untuk mencoba perubahan tanpa mengubah anggaran utama, buat uji coba.
    </p>
    <div class="aksi">
      <a class="btn btn-primary" href="/anggaran/sub">Susun rincian belanja</a>
      <a class="btn btn-ghost" href="/anggaran/bandingkan">Bandingkan</a>
      <a class="btn btn-ghost" href="/anggaran/uji-coba">Buat uji coba</a>
    </div>
  {/if}

  {#if menggeser && urutan.resmi}
    <form onsubmit={(e) => { e.preventDefault(); mulaiGeser(); }}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input" aria-label="Nama pergeseran" autofocus bind:value={nama} placeholder="Nama, misalnya: konsumsi rapat ke perjalanan dinas" />
      <button class="btn btn-primary" disabled={sibuk || !nama.trim()}>Mulai menggeser</button>
      <button type="button" class="btn btn-ghost" onclick={() => menggeser = false}>Batal</button>
      <span class="kecil">Disalin dari {urutan.resmi.rekam_id ? urutan.resmi.nama : aktif ? "uji coba yang sedang dikerjakan" : "anggaran utama"} sebagai uji coba. Anggaran utama tidak berubah.</span>
    </form>
  {/if}

  {#if aktif && belumDicatat}
    <div class="baris">
      <span class="nama">Anggaran utama sudah berbeda dari {urutan.resmi!.nama}<span class="kecil blok">Belum dicatat sebagai {urutan.nama}</span></span>
      <a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=utama">Periksa dan catat</a>
    </div>
  {/if}
  {#if kas}
    <div class="baris">
      <span class="nama">Anggaran kas<span class="kecil blok">{kas}</span></span>
      <a class="btn btn-ghost" href="/anggaran/kas">Buka</a>
    </div>
  {/if}
  {#each lain.slice(0, TAMPIL) as u (u.id)}
    <div class="baris">
      <span class="nama">{u.nama}<span class="kecil blok">Uji coba{aktif ? " lain" : ""}, diubah {formatWaktu(u.updated_at)}</span></span>
      {#if urutan.resmi}<a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=u{u.id}">Cek pergeseran</a>{/if}
      <button class="btn btn-ghost" disabled={sibuk} onclick={() => lanjutkan(u)}>Lanjutkan</button>
    </div>
  {/each}
  {#if lain.length > TAMPIL}
    <a class="tautan" href="/anggaran/uji-coba">Lihat semua uji coba ({ruang.uji_coba.length})</a>
  {/if}
</section>

<style>
  section { padding: 16px; margin-bottom: 16px; font-size: 13px; }
  .uji { border-color: var(--warning); }
  h3 { font-size: 16px; margin: 2px 0 4px; overflow-wrap: anywhere; }
  p { color: var(--text-2); }
  .aksi { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }
  .kecil { font-size: 11px; color: var(--text-2); }
  .blok { display: block; }
  .tautan { font-size: 12px; color: var(--accent); }
  .tautan:hover { text-decoration: underline; }
  .baris { display: flex; align-items: center; gap: 8px; margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--border); }
  .baris .btn { font-size: 11px; padding: 4px 10px; }
  .nama { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  form { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; padding: 12px; border-radius: 8px; background: var(--surface-2); }
  form .input { flex: 1; min-width: 240px; background: var(--surface); }
  form .kecil { flex-basis: 100%; }
</style>
