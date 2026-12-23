<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { formatRp, formatWaktu } from "$lib/format";
  import type { Rekam, RuangKerja } from "$lib/stores/ruang-kerja";
  import { adalahPergeseran, barisDasar, type Penetapan } from "$lib/tag";
  import { namaTahap } from "$lib/tahap";
  import LencanaTag from "./LencanaTag.svelte";

  interface Props {
    anggaranId: number;
    ruang: RuangKerja;
    penetapan: Penetapan[];
    onberitag: (rekam: Rekam) => void;
    onberubah: () => Promise<void>;
  }
  let { anggaranId, ruang, penetapan, onberitag, onberubah }: Props = $props();

  const TAMPIL = 8;

  let pesan = $state("");
  let sibuk = $state(false);
  let semua = $state(false);

  let aktif = $derived(ruang.uji_coba.find(u => u.id === ruang.uji_coba_aktif_id) ?? null);
  /** Rekam anggaran utama dan uji coba yang sedang dikerjakan, ditambah tag lama yang tidak punya rekam */
  let baris = $derived([
    ...ruang.rekam
      .filter(r => r.uji_coba_id === null || r.uji_coba_id === aktif?.id)
      .map(r => ({ kunci: `r${r.id}`, waktu: r.created_at, rekam: r as Rekam | null, tag: penetapan.filter(p => p.rekam_id === r.id) })),
    ...penetapan
      .filter(p => p.rekam_id === null)
      .map(p => ({ kunci: `p${p.id}`, waktu: p.created_at, rekam: null as Rekam | null, tag: [p] })),
  ].toSorted((a, b) => b.waktu.localeCompare(a.waktu) || (b.rekam?.id ?? 0) - (a.rekam?.id ?? 0)));

  async function rekam() {
    if (sibuk || !ruang.belum_direkam) return;
    sibuk = true;
    try {
      await invoke("rekam", { anggaranId, pesan: pesan.trim() || null });
      pesan = "";
      toast.success("Isi anggaran direkam");
      await onberubah();
    } catch (e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  function selisih(r: Rekam) {
    const sebelum = ruang.rekam.find(s => s.id === r.induk_id);
    if (!sebelum) return "rekam pertama";
    const n = r.ringkasan.total_rincian - sebelum.ringkasan.total_rincian;
    return Math.abs(n) < 0.5 ? "total tetap" : (n > 0 ? "+" : "−") + formatRp(Math.abs(n));
  }
</script>

<section class="card">
  <h3>Riwayat</h3>
  <p class="kecil">Rekam menyimpan salinan penuh isi anggaran, jadi Anda selalu bisa kembali ke sana. Tag menandai rekam yang sudah punya dasar hukum.</p>

  {#if (aktif?.ringkasan ?? ruang.utama).jumlah_sub_kegiatan}
    <form onsubmit={(e) => { e.preventDefault(); rekam(); }}>
      <input class="input" aria-label="Catatan rekam" bind:value={pesan} disabled={!ruang.belum_direkam}
        placeholder={ruang.belum_direkam ? "Catatan, misalnya: sebelum asistensi TAPD (boleh kosong)" : "Semua perubahan sudah direkam"} />
      <button class="btn btn-primary" disabled={sibuk || !ruang.belum_direkam}>Rekam</button>
    </form>
    <p class="kecil">
      {aktif ? "Uji coba ini" : "Anggaran utama"} {ruang.belum_direkam ? "punya perubahan yang belum direkam." : "belum berubah sejak rekam terakhir, jadi belum ada yang perlu direkam."}
    </p>
  {/if}

  {#each semua ? baris : baris.slice(0, TAMPIL) as b (b.kunci)}
    <div class="baris">
      <div class="nama">
        <span class="judul">
          {#each b.tag as p (p.id)}<LencanaTag tag={p} />{/each}
          {b.rekam ? b.rekam.pesan ?? "(tanpa catatan)" : barisDasar(b.tag[0]).join("; ")}
        </span>
        <span class="kecil blok">
          {formatWaktu(b.waktu)}{#if b.rekam}{b.rekam.jenis === "otomatis" ? ", otomatis" : ""}{b.rekam.tahap ? `, tahap ${namaTahap(b.rekam.tahap)}` : ""}{aktif ? (b.rekam.uji_coba_id === null ? ", anggaran utama" : ", uji coba ini") : ""}{/if}
        </span>
      </div>
      {#if b.rekam}
        <div class="angka">
          {formatRp(b.rekam.ringkasan.total_rincian)}
          <span class="kecil blok">{selisih(b.rekam)}</span>
        </div>
      {/if}
      <div class="aksi">
        {#each b.tag.filter(adalahPergeseran) as p (p.id)}
          <a class="btn btn-ghost" href="/anggaran/pergeseran?lihat=p{p.id}">Lihat yang bergeser</a>
        {:else}
          {#if b.rekam && b.rekam.uji_coba_id === null}
            {@const r = b.rekam}
            <button class="btn btn-ghost" onclick={() => onberitag(r)}>Beri tag</button>
          {/if}
        {/each}
      </div>
    </div>
  {:else}
    <p class="kecil kosong">Belum ada riwayat. Rekam juga dibuat otomatis setiap posisi berpindah atau tag dibuat.</p>
  {/each}
  <div class="bawah">
    {#if baris.length > TAMPIL}
      <button class="btn btn-ghost" onclick={() => semua = !semua}>{semua ? "Tampilkan lebih sedikit" : `Tampilkan semua (${baris.length})`}</button>
    {/if}
    {#if baris.length}<a href="/anggaran/uji-coba">Pulihkan atau hapus rekam</a>{/if}
  </div>
</section>

<style>
  section { padding: 16px; font-size: 13px; }
  h3 { font-size: 13px; font-weight: 600; }
  form { display: flex; gap: 8px; margin: 12px 0 4px; }
  .kecil { font-size: 11px; color: var(--text-2); }
  .blok { display: block; }
  .kosong { margin-top: 12px; }
  .baris { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-bottom: 1px solid var(--border); }
  .nama { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .judul { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font-weight: 600; }
  .angka { text-align: right; white-space: nowrap; font-weight: 700; font-variant-numeric: tabular-nums; }
  .angka .kecil { font-weight: 400; }
  .aksi { display: flex; justify-content: flex-end; gap: 6px; min-width: 130px; }
  .aksi .btn, .bawah .btn { font-size: 11px; padding: 4px 10px; }
  .bawah { display: flex; align-items: center; gap: 12px; margin-top: 10px; }
  .bawah a { font-size: 12px; color: var(--accent); }
</style>
