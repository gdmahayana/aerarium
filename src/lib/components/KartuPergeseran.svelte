<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import type { RuangKerja } from "$lib/stores/ruang-kerja";
  import { adalahPergeseran, formatTanggal, urutanPergeseran, type Penetapan } from "$lib/tag";
  import LencanaTag from "./LencanaTag.svelte";

  let { anggaranId, penetapan }: { anggaranId: number; penetapan: Penetapan[] } = $props();

  const TAMPIL = 4;

  let ruang = $state<RuangKerja | null>(null);
  /** Pergeseran di anggaran utama yang belum dicatat */
  let belumDicatat = $state<{ nilai_geser: number; geser: unknown[] } | null>(null);
  let membuat = $state(false);
  let nama = $state("");
  let sibuk = $state(false);

  let urutan = $derived(urutanPergeseran(penetapan));
  let ujiCoba = $derived((ruang?.uji_coba ?? []).toSorted((a, b) =>
    Number(b.id === ruang!.uji_coba_aktif_id) - Number(a.id === ruang!.uji_coba_aktif_id) || b.updated_at.localeCompare(a.updated_at)));

  onMount(async () => {
    try { ruang = await invoke<RuangKerja>("get_ruang_kerja", { anggaranId }); }
    catch (e) { toast.error(String(e)); }
  });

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

  async function buat() {
    if (sibuk) return;
    sibuk = true;
    try {
      await invoke("buat_uji_coba", { anggaranId, nama, dariRekamId: urutan.resmi?.rekam_id ?? null });
      toast.success(`Uji coba "${nama.trim()}" siap digeser`);
      await goto("/anggaran/sub");
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }
</script>

<section class="card">
  <div class="baris">
    <h3>Pergeseran</h3>
    <button class="btn btn-primary" onclick={() => membuat = !membuat} aria-expanded={membuat}>Geser anggaran</button>
  </div>

  {#if membuat}
    <form onsubmit={(e) => { e.preventDefault(); buat(); }}>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input" aria-label="Nama pergeseran" autofocus bind:value={nama} placeholder="Nama, misalnya: konsumsi rapat ke perjalanan dinas" />
      <button class="btn btn-primary" disabled={sibuk || !nama.trim()}>Mulai menggeser</button>
      <button type="button" class="btn btn-ghost" onclick={() => membuat = false}>Batal</button>
      <span class="kecil">
        Disalin dari {urutan.resmi?.rekam_id ? urutan.resmi.nama : ruang && ruang.uji_coba_aktif_id !== null ? "uji coba yang sedang dikerjakan" : "anggaran utama"} sebagai uji coba. Anggaran utama tidak berubah.
      </span>
    </form>
  {/if}

  {#if belumDicatat}
    <div class="baris isi">
      <div class="nama">
        Anggaran utama sudah berbeda dari {urutan.resmi!.nama}
        <span class="kecil blok">{belumDicatat.nilai_geser ? `Bergeser ${formatRp(belumDicatat.nilai_geser)}, belum` : "Belum"} dicatat sebagai {urutan.nama}</span>
      </div>
      <a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=utama">Periksa dan catat</a>
    </div>
  {/if}
  {#each ujiCoba.slice(0, TAMPIL) as u (u.id)}
    <div class="baris isi">
      <div class="nama">
        {u.nama}
        <span class="kecil blok">Uji coba{u.id === ruang!.uji_coba_aktif_id ? " yang sedang dikerjakan" : ""}, diubah {formatWaktu(u.updated_at)}</span>
      </div>
      <a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=u{u.id}">Cek pergeseran</a>
    </div>
  {/each}
  {#if ujiCoba.length > TAMPIL}
    <a class="kecil tautan" href="/anggaran/uji-coba">Lihat semua uji coba ({ujiCoba.length})</a>
  {/if}

  <div class="riwayat" aria-label="Riwayat pergeseran">
    {#each urutan.riwayat as p, i (p.id)}
      {#if i}<span class="kecil" aria-hidden="true">›</span>{/if}
      {#if adalahPergeseran(p)}
        <a class="titik" href="/anggaran/pergeseran?lihat=p{p.id}" title="Lihat yang bergeser">
          <LencanaTag tag={p} /><span class="kecil">{formatTanggal(p.tanggal)}</span>
        </a>
      {:else}
        <span class="titik"><LencanaTag tag={p} /><span class="kecil">{formatTanggal(p.tanggal)}</span></span>
      {/if}
    {:else}
      <span class="kecil">Belum ada tag DPA. Menggeser sudah bisa dicoba, tetapi baru bisa dicatat resmi setelah DPA diberi tag.</span>
    {/each}
  </div>
</section>

<style>
  section { padding: 16px; margin-bottom: 16px; font-size: 13px; }
  h3 { font-size: 13px; font-weight: 600; }
  .kecil { font-size: 11px; color: var(--text-2); }
  .blok { display: block; }
  .tautan { color: var(--accent); }
  .baris { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .isi { padding: 8px 0; border-bottom: 1px solid var(--border); }
  .nama { min-width: 0; overflow-wrap: anywhere; }
  .btn { font-size: 11px; white-space: nowrap; }
  form { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 12px 0; padding: 12px; border-radius: 8px; background: var(--surface-2); }
  form .input { flex: 1; min-width: 240px; }
  form .kecil { flex-basis: 100%; }
  .riwayat { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }
  .titik { display: inline-flex; align-items: center; gap: 6px; padding: 4px 8px; border: 1px solid var(--border); border-radius: 6px; color: inherit; text-decoration: none; }
  a.titik:hover { background: var(--surface-2); border-color: var(--accent); }
</style>
