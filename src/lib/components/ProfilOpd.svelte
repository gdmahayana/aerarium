<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Modal from "./Modal.svelte";
  import { isianProfil, profilOpd, type Profil } from "$lib/stores/profil";
  import { toast } from "$lib/stores/toast";

  /** `onsimpan` dipanggil setelah tersimpan, karena nomenklatur di Master Data bisa bertambah. */
  let { onsimpan }: { onsimpan: () => void } = $props();

  let sibuk = $state(false);
  let galat = $state("");
  const pertama = $derived(!$profilOpd);

  function tutup() {
    isianProfil.set(null);
    galat = "";
  }

  async function simpan(e: SubmitEvent) {
    e.preventDefault();
    sibuk = true;
    galat = "";
    try {
      profilOpd.set(await invoke<Profil>("simpan_profil_opd", { profil: $isianProfil }));
      tutup();
      toast.success("Profil OPD tersimpan");
      onsimpan();
    } catch (err) { galat = String(err); }
    finally { sibuk = false; }
  }
</script>

<Modal open={$isianProfil !== null} judul="Profil OPD" onclose={tutup}>
  {#if $isianProfil}
    <form onsubmit={simpan}>
      <p class="ket">Dipakai di laporan realisasi, usulan SHS, dan impor nomenklatur dari SIPD.{pertama ? " Bisa diubah lagi di Master Data." : ""}</p>
      <label>Nama OPD<input class="input" required placeholder="mis. Dinas Kesehatan" bind:value={$isianProfil.nama} /></label>
      <div class="dua">
        <label>Singkatan<input class="input" placeholder="mis. Dinkes" bind:value={$isianProfil.singkatan} /></label>
        <label>Kabupaten/Kota<input class="input" placeholder="mis. Kabupaten Contoh" bind:value={$isianProfil.daerah} /></label>
      </div>
      <label>Kode bidang urusan<input class="input kode" required placeholder="mis. 1.02" bind:value={$isianProfil.bidang_urusan} /></label>
      <p class="ket">Dua angka pertama kode program di RKA. Bila OPD memegang beberapa urusan, isi yang dipakai program penunjangnya.
        Nomenklatur 2.13 sudah tersedia di aplikasi; urusan lain diimpor dari SIPD di Master Data.</p>
      {#if galat}<p class="galat" role="alert">{galat}</p>{/if}
      <div class="tombol">
        <button type="button" class="btn btn-ghost" onclick={tutup}>{pertama ? "Nanti" : "Batal"}</button>
        <button class="btn btn-primary" disabled={sibuk}>Simpan</button>
      </div>
    </form>
  {/if}
</Modal>

<style>
  label { display: grid; gap: 6px; margin: 12px 0; font-size: 13px; }
  .dua { display: grid; grid-template-columns: 1fr 1.6fr; gap: 12px; }
  .dua label { margin: 0; }
  .kode { width: 120px; }
  .ket { font-size: 12px; line-height: 1.5; color: var(--text-2); }
  .galat { margin-top: 12px; font-size: 13px; color: var(--danger); }
  .tombol { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
