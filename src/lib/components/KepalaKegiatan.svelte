<script lang="ts">
  import { jalur, namaJalur } from "$lib/stores/jalur";

  /**
   * Judul program dan kegiatan di daftar sub kegiatan, ditaruh sebelum tiap barisnya.
   * Hanya muncul saat program atau kegiatannya berbeda dari baris `sebelum`.
   * `kolom` diisi kalau daftarnya tabel.
   */
  let { kode, sebelum = null, kolom = 0, hanyaProgram = false }: {
    kode: string; sebelum?: string | null; kolom?: number; hanyaProgram?: boolean;
  } = $props();

  let judul = $derived.by(() => {
    const ini = jalur($namaJalur, kode), lama = jalur($namaJalur, sebelum);
    if (!ini) return [];
    return [
      { ...ini.program, kelas: "jalur-program", tampil: ini.program.kode !== lama?.program.kode },
      { ...ini.kegiatan, kelas: "jalur-kegiatan", tampil: !hanyaProgram && ini.kegiatan.kode !== lama?.kegiatan.kode },
    ].filter(t => t.tampil);
  });
</script>

{#each judul as t (t.kelas)}
  {#if kolom}<tr class={t.kelas}><td colspan={kolom}>{t.nama} <span>{t.nama === t.kode ? "" : t.kode}</span></td></tr>
  {:else}<div class={t.kelas}>{t.nama} <span>{t.nama === t.kode ? "" : t.kode}</span></div>{/if}
{/each}
