<script lang="ts">
  import { cariNama, kamusRekening } from "$lib/rekening";

  /** Kode rekening beserta namanya. Halaman pemakai memanggil `muatKamus()`. */
  let { kode }: { kode: string } = $props();
  let r = $derived(cariNama(kode, $kamusRekening));
</script>

<span title={r.induk.join(" › ")} style="display:block; min-width:180px; line-height:1.4;">
  <a href="/kode?kode={kode}" style="font-family:monospace; font-size:11px; padding:1px 6px; border-radius:3px; background:var(--surface-2); color:var(--text-2); white-space:nowrap;">{kode}</a>
  <span style="display:block; font-size:12px; color:{r.nama ? 'var(--text)' : 'var(--text-2)'}; margin-top:2px;">
    {#if r.nama}{r.nama}{:else if r.induk.length}bagian dari {r.induk.at(-1)}{:else}(nama belum ada){/if}
  </span>
</span>
