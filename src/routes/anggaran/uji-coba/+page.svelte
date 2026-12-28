<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { confirm } from "$lib/stores/confirm";
  import { formatRp, formatWaktu } from "$lib/format";
  import {
    kabariHasilMuat, segarkanUjiCobaAktif,
    type HasilMuat, type Rekam, type Ringkasan, type RuangKerja, type UjiCoba,
  } from "$lib/stores/ruang-kerja";
  import type { Penetapan, SuratEdaran } from "$lib/tag";
  import BeriTag from "$lib/components/BeriTag.svelte";
  import MenuTombol from "$lib/components/MenuTombol.svelte";
  import LencanaTag from "$lib/components/LencanaTag.svelte";

  let anggaranId = $state<number | null>(null);
  let tahun = $state(0);
  let data = $state<RuangKerja | null>(null);
  let loading = $state(true);
  let sibuk = $state(false);

  let pesan = $state("");
  let namaBaru = $state("");
  let dariRekam = $state<Rekam | null>(null);
  let inputNama = $state<HTMLInputElement | null>(null);
  let ubahNamaId = $state<number | null>(null);
  let namaUbah = $state("");
  let semuaRekam = $state(false);
  let penetapan = $state<Penetapan[]>([]);
  let suratEdaran = $state<SuratEdaran[]>([]);
  let rekamDitag = $state<Rekam | null>(null);

  let aktif = $derived(data?.uji_coba.find(u => u.id === data?.uji_coba_aktif_id) ?? null);
  let namaCabang = $derived(aktif ? `uji coba "${aktif.nama}"` : "anggaran utama");
  let rekamTampil = $derived(
    data ? data.rekam.filter(r => semuaRekam || r.uji_coba_id === data!.uji_coba_aktif_id) : []
  );

  onMount(async () => {
    try {
      const list = await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran");
      const t = list.find(t => t.aktif);
      if (t) {
        tahun = t.tahun;
        anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: t.id })).id;
        await muat();
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    [data, penetapan, suratEdaran] = await Promise.all([
      invoke<RuangKerja>("get_ruang_kerja", { anggaranId }),
      invoke<Penetapan[]>("get_penetapan", { anggaranId }),
      invoke<SuratEdaran[]>("get_surat_edaran", { anggaranId }),
    ]);
    await segarkanUjiCobaAktif();
  }

  async function jalankan(aksi: () => Promise<void>) {
    if (sibuk) return;
    sibuk = true;
    try { await aksi(); await muat(); }
    catch(e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const rekam = () => jalankan(async () => {
    await invoke("rekam", { anggaranId, pesan: pesan || null });
    pesan = "";
    toast.success("Isi anggaran direkam");
  });

  const buat = () => jalankan(async () => {
    await invoke("buat_uji_coba", { anggaranId, nama: namaBaru, dariRekamId: dariRekam?.id ?? null });
    toast.success(`Uji coba "${namaBaru.trim()}" dibuat dan sedang dikerjakan`);
    namaBaru = ""; dariRekam = null;
  });

  const pindah = (u: UjiCoba | null) => jalankan(async () => {
    const hasil = await invoke<HasilMuat>("pindah_uji_coba", { anggaranId, ujiCobaId: u?.id ?? null });
    kabariHasilMuat(u ? `Melanjutkan uji coba "${u.nama}"` : "Kembali ke anggaran utama", hasil);
  });

  const simpanNama = (id: number) => jalankan(async () => {
    await invoke("ubah_nama_uji_coba", { id, nama: namaUbah });
    ubahNamaId = null;
  });

  const buang = (u: UjiCoba) => {
    const n = data!.rekam.filter(r => r.uji_coba_id === u.id).length;
    confirm(
      `"${u.nama}"${n ? ` beserta ${n} rekamnya` : ""} dihapus permanen. Anggaran utama tidak berubah.`,
      () => jalankan(async () => {
        await invoke("buang_uji_coba", { id: u.id });
        toast.success("Uji coba dibuang");
      }),
      { title: "Buang uji coba?", confirmLabel: "Buang" },
    );
  };

  const pulihkan = (r: Rekam) => confirm(
    `Isi ${namaCabang} diganti dengan isi rekam ini. Isi yang sekarang direkam dulu, jadi bisa dikembalikan.`,
    () => jalankan(async () => {
      kabariHasilMuat("Isi rekam dipulihkan", await invoke<HasilMuat>("pulihkan_rekam", { id: r.id }));
    }),
    { title: "Pulihkan rekam?", confirmLabel: "Pulihkan", danger: false },
  );

  const hapusRekam = (r: Rekam) => confirm(
    "Rekam ini dihapus permanen. Isi anggaran yang sedang dikerjakan tidak berubah.",
    () => jalankan(async () => { await invoke("hapus_rekam", { id: r.id }); }),
    { title: "Hapus rekam?", confirmLabel: "Hapus" },
  );

  function cobaDari(r: Rekam) {
    dariRekam = r;
    inputNama?.focus();
    inputNama?.scrollIntoView({ block: "center" });
  }

  function selisih(r: Ringkasan) {
    const n = r.total_rincian - data!.utama.total_rincian;
    return Math.abs(n) < 0.5 ? "sama dengan utama" : (n > 0 ? "+" : "") + formatRp(n) + " dari utama";
  }
  const tagRekam = (r: Rekam) => penetapan.filter(p => p.rekam_id === r.id);
  const cabangRekam = (r: Rekam) =>
    r.uji_coba_id === null ? "Anggaran utama" : data!.uji_coba.find(u => u.id === r.uji_coba_id)?.nama ?? "";
</script>

{#snippet angka(r: Ringkasan, catatan: string)}
  <div style="text-align:right; font-variant-numeric:tabular-nums;">
    <div style="font-size:14px; font-weight:700;">{formatRp(r.total_rincian)}</div>
    <div style="font-size:12px; color:var(--text-2);">{catatan}</div>
  </div>
{/snippet}

<div class="page-header">
  <h2>Rekam & Uji Coba {tahun || ""}</h2>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-2);">Memuat...</p>
{:else if !data}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  <!-- Rekam -->
  <form class="card" style="padding:16px; margin-bottom:24px;" onsubmit={(e) => { e.preventDefault(); rekam(); }}>
    <div style="display:flex; justify-content:space-between; gap:12px; margin-bottom:10px; font-size:13px;">
      <div>Sedang dikerjakan: <strong>{aktif ? aktif.nama : "Anggaran utama"}</strong></div>
      <div style="color:var(--text-2);">{data.belum_direkam ? "Ada isi yang belum direkam" : "Semua sudah direkam"}</div>
    </div>
    <div style="display:flex; gap:8px;">
      <input class="input" aria-label="Pesan rekam" bind:value={pesan} placeholder="Pesan, misalnya: honorarium dikurangi (boleh kosong)" />
      <button class="btn btn-primary" disabled={sibuk || !data.belum_direkam}>Rekam</button>
      <a href="/anggaran/sub" class="btn btn-ghost">Ubah isi</a>
    </div>
  </form>

  <!-- Uji coba -->
  <h3 style="font-size:14px; margin-bottom:10px;">Uji coba</h3>
  <div class="card" style="margin-bottom:12px;">
    <div class="baris">
      <div style="flex:1;">
        <div style="font-size:13px; font-weight:600;">Anggaran utama</div>
        <div style="font-size:12px; color:var(--text-2);">{data.utama.jumlah_sub_kegiatan} sub kegiatan, {data.utama.jumlah_item} item</div>
      </div>
      {@render angka(data.utama, "pagu " + formatRp(data.utama.total_pagu))}
      <div class="aksi">
        {#if aktif}
          <button class="btn btn-ghost kecil" disabled={sibuk} onclick={() => pindah(null)}>Kembali ke sini</button>
        {:else}
          <span class="badge badge-aktif">Sedang dikerjakan</span>
        {/if}
      </div>
    </div>
    {#each data.uji_coba as u (u.id)}
      <div class="baris">
        <div style="flex:1; min-width:0;">
          {#if ubahNamaId === u.id}
            <form style="display:flex; gap:6px;" onsubmit={(e) => { e.preventDefault(); simpanNama(u.id); }}>
              <input class="input" aria-label="Nama uji coba" bind:value={namaUbah} />
              <button class="btn btn-primary kecil" disabled={sibuk || !namaUbah.trim()}>Simpan</button>
              <button type="button" class="btn btn-ghost kecil" onclick={() => ubahNamaId = null}>Batal</button>
            </form>
          {:else}
            <div style="font-size:13px; font-weight:600; overflow-wrap:anywhere;">{u.nama}</div>
            <div style="font-size:12px; color:var(--text-2);">{u.ringkasan.jumlah_sub_kegiatan} sub kegiatan, {u.ringkasan.jumlah_item} item, dibuat {formatWaktu(u.created_at)}</div>
          {/if}
        </div>
        {@render angka(u.ringkasan, selisih(u.ringkasan))}
        <div class="aksi">
          {#if u.id === aktif?.id}
            <span class="badge badge-aktif">Sedang dikerjakan</span>
          {:else}
            <button class="btn btn-ghost kecil" disabled={sibuk} onclick={() => pindah(u)}>Lanjutkan</button>
          {/if}
          <a class="btn btn-ghost kecil" href="/anggaran/uji-coba/terapkan?id={u.id}">Terapkan</a>
          <MenuTombol ringkas label="Tindakan uji coba {u.nama}">
            <button class="pilihan-menu" disabled={sibuk} onclick={() => { ubahNamaId = u.id; namaUbah = u.nama; }}>Ubah nama</button>
            <button class="pilihan-menu bahaya" disabled={sibuk} onclick={() => buang(u)}>Buang uji coba</button>
          </MenuTombol>
        </div>
      </div>
    {/each}
  </div>
  <form style="display:flex; gap:8px; align-items:center; margin-bottom:28px;" onsubmit={(e) => { e.preventDefault(); buat(); }}>
    <input class="input" style="max-width:360px;" aria-label="Nama uji coba baru" bind:this={inputNama} bind:value={namaBaru} placeholder="Nama skenario, misalnya: perjalanan dinas −10%" />
    <button class="btn btn-primary" disabled={sibuk || !namaBaru.trim()}>Buat uji coba</button>
    <span style="font-size:12px; color:var(--text-2);">
      {#if dariRekam}
        dari rekam "{dariRekam.pesan ?? formatWaktu(dariRekam.created_at)}"
        <button type="button" class="btn btn-ghost kecil" onclick={() => dariRekam = null}>Batal</button>
      {:else}
        disalin dari isi {namaCabang} saat ini
      {/if}
    </span>
  </form>

  <!-- Daftar rekam -->
  <div style="display:flex; justify-content:space-between; align-items:center; margin-bottom:10px;">
    <h3 style="font-size:14px;">Daftar rekam</h3>
    <label style="font-size:12px; color:var(--text-2); display:flex; gap:6px; align-items:center;">
      <input type="checkbox" bind:checked={semuaRekam} /> Tampilkan rekam dari semua uji coba
    </label>
  </div>
  <div class="card">
    {#each rekamTampil as r (r.id)}
      <div class="baris">
        <div style="flex:1; min-width:0;">
          <div style="font-size:13px; font-weight:{r.jenis === "otomatis" ? 400 : 600}; overflow-wrap:anywhere;">
            {r.pesan ?? "(tanpa pesan)"}
            {#each tagRekam(r) as p (p.id)}<LencanaTag tag={p} />{" "}{/each}
          </div>
          <div style="font-size:12px; color:var(--text-2);">
            {formatWaktu(r.created_at)}{r.jenis === "manual" ? "" : ", " + r.jenis}{semuaRekam ? ", " + cabangRekam(r) : ""}
          </div>
        </div>
        {@render angka(r.ringkasan, r.ringkasan.jumlah_item + " item")}
        <div class="aksi">
          <button class="btn btn-ghost kecil" disabled={sibuk} onclick={() => pulihkan(r)}>Pulihkan</button>
          <MenuTombol ringkas label="Tindakan rekam {r.pesan ?? formatWaktu(r.created_at)}">
            <button class="pilihan-menu" disabled={sibuk} onclick={() => cobaDari(r)}>Buat uji coba dari sini</button>
            {#if r.uji_coba_id === null}
              <button class="pilihan-menu" disabled={sibuk} onclick={() => rekamDitag = r}>Beri tag resmi</button>
            {/if}
            {#if !tagRekam(r).length}
              <button class="pilihan-menu bahaya" disabled={sibuk} onclick={() => hapusRekam(r)}>Hapus rekam</button>
            {/if}
          </MenuTombol>
        </div>
      </div>
    {:else}
      <p style="padding:20px 16px; font-size:13px; color:var(--text-2);">Belum ada rekam di {namaCabang}.</p>
    {/each}
  </div>

  {#if rekamDitag && anggaranId !== null}
    <BeriTag
      {anggaranId} {penetapan} {suratEdaran} rekam={rekamDitag}
      onclose={() => rekamDitag = null}
      onselesai={() => { rekamDitag = null; muat().catch(e => toast.error(String(e))); }}
    />
  {/if}
{/if}

<style>
  .baris { display: flex; align-items: center; gap: 16px; padding: 12px 16px; }
  .baris + .baris { border-top: 1px solid var(--border); }
  .aksi { display: flex; justify-content: flex-end; align-items: center; gap: 6px; min-width: 350px; }
  .kecil { font-size:12px; padding: 4px 10px; }
</style>
