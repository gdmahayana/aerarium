<script lang="ts" module>
  export interface HasilAmbil {
    diubah: number; ditambah: number; dihapus: number;
    pagu: number; total: number;
    /** Kunci pilihan di halaman Bandingkan */
    sebelum: string; sesudah: string;
  }
</script>

<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Modal from "$lib/components/Modal.svelte";
  import { formatRp } from "$lib/format";
  import { tulisAngka } from "$lib/angka";
  import { toast } from "$lib/stores/toast";
  import type { Penetapan } from "$lib/tag";
  import { pengaruh, tulisSelisih, tulisWaktu, type ItemSipd, type SisiSipd, type SubSipd } from "$lib/sipd";

  interface Props {
    anggaranId: number;
    sub: SubSipd;
    /** Item yang belum sama dengan SIPD */
    item: ItemSipd[];
    /** Nama cabang yang akan berubah */
    tujuan: string;
    onclose: () => void;
    onselesai: (h: HasilAmbil) => void;
  }
  let { anggaranId, sub, item, tujuan, onclose, onselesai }: Props = $props();

  // Sengaja kosong: tiap perubahan dilihat dulu sebelum dicentang
  let dipilih = $state<string[]>([]);
  let menyimpan = $state(false);

  let totalSesudah = $derived(item.filter(i => dipilih.includes(i.kunci)).reduce((n, i) => n - pengaruh(i), sub.total_rencana));

  const TINDAKAN = { belum_diinput: "Hapus", berbeda: "Ubah", hanya_sipd: "Tambah", selesai: "" };
  const hitungan = (s: SisiSipd) => `${s.koefisien} × ${tulisAngka(s.harga)}${s.ppn ? ` + PPN ${tulisAngka(s.ppn)}%` : ""}`;

  async function ambil() {
    menyimpan = true;
    try {
      const h = await invoke<Omit<HasilAmbil, "sebelum" | "sesudah"> & { rekam_sebelum: number; rekam_sesudah: number }>(
        "ambil_dari_sipd", { anggaranId, unggahanId: sub.unggahan!.id, kunci: dipilih },
      );
      // Rekam yang bertag tampil sebagai tagnya di Bandingkan
      const tag = await invoke<Penetapan[]>("get_penetapan", { anggaranId }).catch(() => []);
      const kunci = (id: number) => {
        const t = tag.find(p => p.rekam_id === id && p.sampai_item);
        return t ? `p${t.id}` : `r${id}`;
      };
      onselesai({ ...h, sebelum: kunci(h.rekam_sebelum), sesudah: kunci(h.rekam_sesudah) });
    } catch (e) {
      toast.error(String(e), 10000);
    } finally {
      menyimpan = false;
    }
  }
</script>

{#snippet sisi(judul: string, s: SisiSipd | null, kosong: string)}
  <div class="sisi">
    <div class="kecil">{judul}</div>
    {#if s}
      <div class="total">{formatRp(s.total)}</div>
      <div class="kecil">{hitungan(s)}</div>
    {:else}
      <div class="kecil">{kosong}</div>
    {/if}
  </div>
{/snippet}

<Modal open judul="Ambil dari SIPD ke rencana" lebar={820} {onclose}>
  <p class="keterangan">
    {sub.uraian} <span class="kecil">{sub.kode}</span><br />
    Menurut ekspor {tulisWaktu(sub.unggahan!.waktu_ekspor)}. Yang berubah: <strong>{tujuan}</strong>. Centang item yang mengikuti SIPD; yang tidak dicentang tetap.
  </p>
  <label class="semua">
    <input type="checkbox" checked={dipilih.length === item.length} indeterminate={dipilih.length > 0 && dipilih.length < item.length}
      onchange={e => dipilih = e.currentTarget.checked ? item.map(i => i.kunci) : []} />
    Centang semua
  </label>
  <div class="daftar">
    {#each item as i (i.kunci)}
      <label class="item" class:dipilih={dipilih.includes(i.kunci)}>
        <input type="checkbox" value={i.kunci} bind:group={dipilih} />
        <div style="min-width:0;">
          <div class="nama"><span class="tindakan" class:hapus={i.status === "belum_diinput"}>{TINDAKAN[i.status]}</span> {i.uraian}{#if i.spesifikasi && i.spesifikasi !== "-"}{" "}<span class="kecil">({i.spesifikasi})</span>{/if}</div>
          <div class="kecil">{i.kode_rekening} {i.uraian_rekening}</div>
          {#each i.beda as b}
            <div class="beda">{b.isian}: {b.rencana} → <strong>{b.sipd}</strong></div>
          {/each}
          {#if i.status === "belum_diinput"}<div class="beda">Tidak ada di SIPD. Centang bila memang dihapus, bukan belum diinput.</div>{/if}
          {#if i.dugaan}<div class="beda">Dipasangkan karena mirip. Periksa apakah memang item yang sama.</div>{/if}
        </div>
        {@render sisi("Sekarang", i.rencana, "tidak ada")}
        {@render sisi("Sesudahnya", i.sipd, "dihapus")}
      </label>
    {/each}
  </div>
  <div class="kaki">
    <div>
      Total rincian {formatRp(sub.total_rencana)} → <strong>{formatRp(totalSesudah)}</strong>
      <span class="kecil">({tulisSelisih(totalSesudah - sub.total_rencana)})</span>
      <div class="kecil">Pagu tidak ikut berubah. Keadaan sebelum dan sesudahnya direkam.</div>
    </div>
    <button class="btn btn-ghost" onclick={onclose}>Batal</button>
    <button class="btn btn-primary" onclick={ambil} disabled={menyimpan || !dipilih.length}>
      {menyimpan ? "Mengambil..." : dipilih.length ? `Ambil ${dipilih.length} item` : "Ambil"}
    </button>
  </div>
</Modal>

<style>
  .kecil { font-size: 12px; font-weight: 400; color: var(--text-3); }
  .keterangan { margin-bottom: 12px; font-size: 13px; line-height: 1.6; color: var(--text-2); }
  .semua { display: flex; align-items: center; gap: 10px; padding: 0 12px 8px; font-size: 12px; color: var(--text-2); cursor: pointer; }
  .daftar { max-height: 50vh; overflow-y: auto; border: 1px solid var(--border); border-radius: 8px; }
  .item { display: grid; grid-template-columns: auto minmax(0, 1fr) 160px 160px; gap: 12px; align-items: start; padding: 10px 12px; font-size: 12px; cursor: pointer; }
  .item + .item { border-top: 1px solid var(--border); }
  .item.dipilih { background: var(--surface-2); }
  .nama { font-size: 13px; font-weight: 600; color: var(--text); overflow-wrap: anywhere; }
  .tindakan { color: var(--accent); font-weight: 700; }
  .tindakan.hapus { color: var(--danger); }
  .beda { color: var(--warning); }
  .sisi { text-align: right; font-variant-numeric: tabular-nums; }
  .total { font-weight: 600; color: var(--text); }
  .kaki { display: flex; align-items: center; gap: 8px; margin-top: 16px; font-size: 13px; color: var(--text); }
  .kaki > :first-child { flex: 1; }
</style>
