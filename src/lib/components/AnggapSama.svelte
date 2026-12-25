<script lang="ts">
  import { aturAnggapSama, type Kecil } from "$lib/anggap";
  import { toast } from "$lib/stores/toast";

  interface Props {
    anggaranId: number;
    /** Perbedaan kecil di item ini */
    kecil: Kecil[];
    /** Semua perbedaan kecil yang sedang tampil, untuk menawarkan yang sejenis sekaligus */
    semua?: Kecil[];
    /** Batalkan yang sudah dianggap sama */
    batal?: boolean;
    onubah: () => void | Promise<void>;
  }
  let { anggaranId, kecil, semua = [], batal = false, onubah }: Props = $props();

  let menyimpan = $state(false);
  let sejenis = $derived.by(() => {
    const jenis = new Set(kecil.map(k => k.jenis));
    return semua.filter(k => jenis.has(k.jenis));
  });

  async function atur(daftar: Kecil[]) {
    menyimpan = true;
    try {
      await aturAnggapSama(anggaranId, daftar, !batal);
      await onubah();
    } catch (e) {
      toast.error(String(e));
    } finally {
      menyimpan = false;
    }
  }
</script>

{#if kecil.length}
  <div class="tombol">
    <button disabled={menyimpan} onclick={() => atur(kecil)}
      title={batal ? "Tampilkan lagi perbedaannya" : "Sembunyikan perbedaan ini. Muncul lagi bila salah satu isinya berubah."}>
      {batal ? "Batalkan" : "Anggap sama"}
    </button>
    {#if !batal && sejenis.length > kecil.length}
      <button disabled={menyimpan} onclick={() => atur(sejenis)}>Anggap sama semua yang sejenis ({sejenis.length})</button>
    {/if}
  </div>
{/if}

<style>
  .tombol { display: flex; gap: 12px; margin-top: 3px; }
  button {
    background: none; border: none; padding: 0; cursor: pointer; font: inherit; font-size: 11px; font-weight: 600;
    color: var(--accent); text-decoration: underline; text-underline-offset: 2px;
  }
  button:disabled { opacity: 0.5; cursor: default; }
</style>
