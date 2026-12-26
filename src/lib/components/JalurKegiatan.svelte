<script lang="ts">
  import { jalur, namaJalur } from "$lib/stores/jalur";

  /** Program dan kegiatan di atas satu sub kegiatan, untuk halaman atau kartu yang memuat satu sub kegiatan */
  let { kode }: { kode: string | null | undefined } = $props();
  let j = $derived(jalur($namaJalur, kode));
</script>

{#if j}<div class="jalur"><span title="Program {j.program.kode}">{j.program.nama}</span> › <span title="Kegiatan {j.kegiatan.kode}">{j.kegiatan.nama}</span></div>{/if}

<style>
  .jalur { font-size: 12px; font-weight: 400; color: var(--text-2); overflow-wrap: anywhere; }
</style>
