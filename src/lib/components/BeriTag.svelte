<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import { ujiCobaAktif, type Rekam } from "$lib/stores/ruang-kerja";
  import { JENIS_TAG, formatTanggal, type DasarHukum, type JenisTag, type Penetapan, type SuratEdaran } from "$lib/tag";
  import Modal from "./Modal.svelte";

  interface Props {
    anggaranId: number;
    penetapan: Penetapan[];
    suratEdaran: SuratEdaran[];
    /** Jenis yang terpilih saat dibuka; tanpa ini, tag berikutnya dalam siklus */
    awal?: JenisTag;
    /** Rekam yang diberi tag; null berarti isi anggaran utama saat ini */
    rekam?: Rekam | null;
    /** Diisi untuk memperbaiki dasar hukum tag yang sudah ada */
    ubah?: Penetapan | null;
    onclose: () => void;
    onselesai: () => void;
  }
  let { anggaranId, penetapan, suratEdaran, awal, rekam = null, ubah = null, onclose, onselesai }: Props = $props();

  // Pergeseran dicatat di halamannya sendiri karena penyetujunya dihitung dari isinya
  const urutan: JenisTag[] = ["RKA", "APBD", "DPA", "DPPA"];

  function terakhir(...jenis: JenisTag[]) {
    return penetapan.findLast(p => jenis.includes(p.jenis));
  }

  /** Tag berikutnya dalam siklus, sebagai pilihan awal saja */
  function jenisAwal(): JenisTag {
    const i = Math.max(-1, ...penetapan.map(p => urutan.indexOf(p.jenis)));
    return urutan[Math.min(i + 1, urutan.length - 1)];
  }

  /** Perda dan Perkada disalin dari tag sebelumnya di siklus yang sama. */
  function isiAwal(jenis: JenisTag) {
    const asal = ubah ?? (jenis === "DPA" ? terakhir("APBD", "DPA") : jenis === "DPPA" ? terakhir("DPPA") : undefined);
    return {
      nomor: ubah?.nomor ?? "",
      tanggal: ubah?.tanggal ?? "",
      surat_edaran_id: ubah?.surat_edaran_id ?? (jenis === "RKA" ? suratEdaran.at(-1)?.id ?? null : null),
      perda_nomor: asal?.perda_nomor ?? "",
      perda_tanggal: asal?.perda_tanggal ?? "",
      perkada_nomor: asal?.perkada_nomor ?? "",
      perkada_tanggal: asal?.perkada_tanggal ?? "",
    };
  }

  let jenis = $state<JenisTag>(untrack(() => ubah?.jenis ?? awal ?? jenisAwal()));
  let f = $state(untrack(() => isiAwal(jenis)));
  let menyimpan = $state(false);

  let perubahan = $derived(jenis === "DPPA" ? "Perubahan APBD" : "APBD");
  let terhalangUjiCoba = $derived(!ubah && !rekam && $ujiCobaAktif !== null);
  // Disebut satu per satu: di WebKitGTK kolom tanggal yang kosong tampak seperti
  // sudah terisi tanggal hari ini.
  let belum = $derived(
    jenis === "RKA"
      ? (f.surat_edaran_id === null ? ["Surat Edaran"] : [])
      : ([
          [f.perda_nomor, "nomor Perda"],
          [f.perda_tanggal, "tanggal Perda"],
          [f.perkada_nomor, "nomor Perkada"],
          [f.perkada_tanggal, "tanggal Perkada"],
          [jenis === "APBD" || f.tanggal, "tanggal pengesahan"],
        ] as [string | true, string][]).filter(([isi]) => isi !== true && !isi.trim()).map(([, nama]) => nama)
  );

  async function simpan() {
    menyimpan = true;
    try {
      const dasar: DasarHukum = { ...f, persetujuan: [] };
      if (ubah) {
        await invoke("perbaiki_dasar_hukum", { id: ubah.id, dasar });
        toast.success(`Dasar hukum ${jenis} diperbaiki`);
      } else {
        await invoke("tetapkan", { input: { anggaran_id: anggaranId, jenis, rekam_id: rekam?.id ?? null, dasar } });
        toast.success(`Tag ${jenis} dibuat`);
      }
      onselesai();
    } catch (e) {
      toast.error(String(e));
    } finally {
      menyimpan = false;
    }
  }
</script>

{#snippet dokumen(nama: string, contoh: string, nomor: "perda_nomor" | "perkada_nomor", tanggal: "perda_tanggal" | "perkada_tanggal")}
  <div class="pasangan">
    <label>Nomor {nama}<input class="input" bind:value={f[nomor]} placeholder={contoh} /></label>
    <label>Tanggal<input class="input" type="date" bind:value={f[tanggal]} /></label>
  </div>
{/snippet}

<Modal open judul={ubah ? `Perbaiki dasar hukum ${jenis}` : "Beri tag resmi"} {onclose}>
  <form onsubmit={(e) => { e.preventDefault(); simpan(); }}>
    {#if ubah}
      <p>Hanya nomor dan tanggal yang berubah. Isi anggaran di tag ini tetap.</p>
    {:else}
      <p>
        {#if rekam}
          Untuk rekam <strong>{rekam.pesan ?? "(tanpa pesan)"}</strong>, {formatWaktu(rekam.created_at)}, {formatRp(rekam.ringkasan.total_rincian)}.
        {:else}
          Untuk isi anggaran utama saat ini.
        {/if}
      </p>
      <div class="jenis" role="group" aria-label="Jenis tag">
        {#each urutan as j}
          <button type="button" class="btn {jenis === j ? 'btn-primary' : 'btn-ghost'}" aria-pressed={jenis === j}
            onclick={() => { jenis = j; f = isiAwal(j); }}>{j}</button>
        {/each}
      </div>
      <p>{JENIS_TAG[jenis].arti}. Pergeseran dicatat lewat tombol Geser anggaran, yang muncul setelah ada tag DPA.</p>
    {/if}

    {#if jenis === "RKA"}
      {#if suratEdaran.length}
        <label>Surat Edaran Kepala Daerah
          <select class="input" bind:value={f.surat_edaran_id}>
            {#each suratEdaran as se (se.id)}
              <option value={se.id}>{se.nomor}, {formatTanggal(se.tanggal)}{se.jenis === "perubahan" ? " (perubahan)" : ""}</option>
            {/each}
          </select>
        </label>
      {:else}
        <p class="perhatian">Belum ada Surat Edaran. Tambahkan dulu di halaman <a href="/anggaran" onclick={onclose}>Anggaran</a>, di langkah RKA.</p>
      {/if}
    {:else}
      {@render dokumen(`Perda ${perubahan}`, "mis. 9 Tahun 2026", "perda_nomor", "perda_tanggal")}
      {@render dokumen(`Perkada Penjabaran ${perubahan}`, "mis. 55 Tahun 2026", "perkada_nomor", "perkada_tanggal")}
      {#if jenis !== "APBD"}
        <div class="pasangan">
          <label>Nomor {jenis} (boleh kosong)<input class="input" bind:value={f.nomor} /></label>
          <label>Tanggal pengesahan<input class="input" type="date" bind:value={f.tanggal} /></label>
        </div>
      {/if}
    {/if}

    {#if terhalangUjiCoba}
      <p class="perhatian">Anda sedang di uji coba "{$ujiCobaAktif?.nama}". Kembali ke anggaran utama dulu, atau beri tag pada salah satu rekam anggaran utama.</p>
    {:else if !ubah}
      <p>Isi yang diberi tag terkunci dan tag tidak bisa dihapus. Anggaran utama dan uji coba tetap bebas diubah sesudahnya.</p>
    {/if}
    <div class="aksi">
      {#if belum.length}<span>Belum diisi: {belum.join(", ")}</span>{/if}
      <button type="button" class="btn btn-ghost" onclick={onclose}>Batal</button>
      <button class="btn btn-primary" disabled={menyimpan || belum.length > 0 || terhalangUjiCoba}>{ubah ? "Simpan" : `Beri tag ${jenis}`}</button>
    </div>
  </form>
</Modal>

<style>
  form { display: flex; flex-direction: column; gap: 12px; }
  p { margin: 0; font-size: 12px; line-height: 1.5; color: var(--text-2); }
  a { color: var(--accent); }
  .perhatian { color: var(--warning); }
  .jenis { display: flex; gap: 6px; }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--text-2); }
  .pasangan { display: grid; grid-template-columns: 1fr 160px; gap: 10px; }
  .aksi { display: flex; justify-content: flex-end; align-items: center; gap: 8px; }
  .aksi span { flex: 1; font-size: 11px; color: var(--text-2); }
  .aksi button { white-space: nowrap; }
</style>
