<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { kabariHasilMuat, segarkanUjiCobaAktif, ujiCobaAktif, type HasilMuat } from "$lib/stores/ruang-kerja";
  import { PEJABAT, type DasarHukum, type JenisTag, type Penetapan, type Persetujuan } from "$lib/tag";
  import Modal from "./Modal.svelte";

  interface Props {
    anggaranId: number;
    /** Pergeseran yang akan dicatat dari isi anggaran utama saat ini */
    baru?: { jenis: JenisTag; nama: string; penyetuju: Pick<Persetujuan, "pejabat" | "jenis">[] };
    /** Diisi untuk memperbaiki nomor dan tanggal pergeseran yang sudah dicatat */
    ubah?: Penetapan;
    onclose: () => void;
    onselesai: () => void;
  }
  let { anggaranId, baru, ubah, onclose, onselesai }: Props = $props();

  let nama = $derived(ubah?.nama ?? baru?.nama ?? "");
  let setelahPerubahan = $derived((ubah?.jenis ?? baru?.jenis) === "PERGESERAN_DPPA");
  let nomor = $state(untrack(() => ubah?.nomor ?? ""));
  let tanggal = $state(untrack(() => ubah?.tanggal ?? ""));
  let setuju = $state(untrack(() =>
    ubah
      ? ubah.persetujuan.map(p => ({ ...p, nomor: p.nomor ?? "", tanggal: p.tanggal ?? "" }))
      : (baru?.penyetuju ?? []).map(p => ({ pejabat: p.pejabat, jenis: p.jenis, nomor: "", tanggal: "" }))
  ));
  let menyimpan = $state(false);

  // Disebut satu per satu: di WebKitGTK kolom tanggal yang kosong tampak seperti
  // sudah terisi tanggal hari ini.
  let belum = $derived([
    ...setuju.flatMap(p => [
      ...(PEJABAT[p.pejabat].wajibNomor && !p.nomor.trim() ? [`nomor ${PEJABAT[p.pejabat].dokumen}`] : []),
      ...(p.tanggal ? [] : [`tanggal ${PEJABAT[p.pejabat].dokumen}`]),
    ]),
    ...(tanggal ? [] : ["tanggal pengesahan PPKD"]),
  ]);

  async function simpan() {
    menyimpan = true;
    try {
      const dasar: DasarHukum = {
        nomor, tanggal, surat_edaran_id: null, perda_nomor: null, perda_tanggal: null,
        perkada_nomor: null, perkada_tanggal: null, persetujuan: setuju,
      };
      if (ubah) {
        await invoke("perbaiki_dasar_hukum", { id: ubah.id, dasar });
        toast.success(`Dasar hukum ${nama} diperbaiki`);
      } else {
        if ($ujiCobaAktif) {
          const hasil = await invoke<HasilMuat>("pindah_uji_coba", { anggaranId, ujiCobaId: null });
          await segarkanUjiCobaAktif();
          kabariHasilMuat("Kembali ke anggaran utama", hasil);
        }
        await invoke("tetapkan", { input: { anggaran_id: anggaranId, jenis: baru!.jenis, rekam_id: null, dasar } });
        toast.success(`${nama} dicatat di riwayat resmi. Lanjutkan dengan menyesuaikan Anggaran Kas.`, 8000);
      }
      onselesai();
    } catch (e) {
      toast.error(String(e));
    } finally {
      menyimpan = false;
    }
  }
</script>

<Modal open judul={ubah ? `Perbaiki dasar hukum ${nama}` : `Catat ${nama}`} {onclose}>
  <form onsubmit={(e) => { e.preventDefault(); simpan(); }}>
    {#if ubah}
      <p>Hanya nomor dan tanggal yang berubah. Isi anggaran di tag ini tetap.</p>
    {:else}
      <p>Isi sesuai dokumen yang sudah terbit. Pejabatnya ditentukan dari yang bergeser.</p>
    {/if}

    {#each setuju as p (p.pejabat)}
      {@const info = PEJABAT[p.pejabat]}
      <fieldset>
        <legend>{info.dokumen}</legend>
        <p>{p.jenis.join(", ")}</p>
        <div class="pasangan">
          <label>Nomor{info.wajibNomor ? "" : " (boleh kosong)"}<input class="input" bind:value={p.nomor} /></label>
          <label>Tanggal<input class="input" type="date" bind:value={p.tanggal} /></label>
        </div>
      </fieldset>
    {/each}
    <fieldset>
      <legend>Pengesahan {setelahPerubahan ? "perubahan DPPA" : "perubahan DPA"} oleh PPKD</legend>
      <div class="pasangan">
        <label>Nomor (boleh kosong)<input class="input" bind:value={nomor} /></label>
        <label>Tanggal<input class="input" type="date" bind:value={tanggal} /></label>
      </div>
    </fieldset>

    {#if !ubah}
      <ul>
        <li>Anggaran kas ikut digeser. Sesuaikan di menu Anggaran Kas setelah ini dicatat.</li>
        <li>{setelahPerubahan
          ? "Pergeseran ini nanti dilaporkan dalam Laporan Realisasi Anggaran."
          : "Pergeseran ini nanti ditampung dalam Perubahan APBD."}</li>
        <li>Isi yang dicatat terkunci dan tidak bisa dihapus. Anggaran utama dan uji coba tetap bebas diubah.</li>
        {#if $ujiCobaAktif}<li>Anda akan dikembalikan ke anggaran utama. Isi uji coba "{$ujiCobaAktif.nama}" tetap tersimpan.</li>{/if}
      </ul>
    {/if}
    <div class="aksi">
      {#if belum.length}<span>Belum diisi: {belum.join(", ")}</span>{/if}
      <button type="button" class="btn btn-ghost" onclick={onclose}>Batal</button>
      <button class="btn btn-primary" disabled={menyimpan || belum.length > 0}>{ubah ? "Simpan" : "Catat"}</button>
    </div>
  </form>
</Modal>

<style>
  form { display: flex; flex-direction: column; gap: 14px; }
  p, ul { font-size: 12px; line-height: 1.5; color: var(--text-2); }
  ul { padding-left: 18px; list-style: disc; }
  fieldset { border: none; min-width: 0; }
  legend { font-size: 13px; font-weight: 600; color: var(--text); }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-2); }
  .pasangan { display: grid; grid-template-columns: 1fr 160px; gap: 10px; margin-top: 6px; }
  .aksi { display: flex; justify-content: flex-end; align-items: center; gap: 8px; }
  .aksi span { flex: 1; font-size: 11px; color: var(--text-2); }
</style>
