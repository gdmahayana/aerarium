<script lang="ts">
  import JalurKegiatan from "$lib/components/JalurKegiatan.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { goto } from "$app/navigation";
  import { page } from "$app/stores";
  import { toast } from "$lib/stores/toast";
  import { formatRp } from "$lib/format";
  import { kabariHasilMuat, type HasilMuat } from "$lib/stores/ruang-kerja";

  interface Perubahan {
    kunci: string;
    label: string;
    jenis: "tambah" | "hapus" | "ubah";
    /** Sisi yang mengubahnya sejak uji coba dibuat */
    asal: "uji" | "utama" | "keduanya";
    disarankan: boolean;
    nilai_utama: number;
    nilai_uji: number;
    perubahan: string[];
    di_utama: string[];
    realisasi: number;
    rekening: string;
    kelompok: string;
  }
  interface PerubahanSub {
    kode: string;
    uraian: string;
    ada_di_utama: boolean;
    pagu_utama: number;
    rincian_utama: number;
    sub: Perubahan | null;
    item: Perubahan[];
  }
  interface DaftarPerubahan {
    uji_coba_id: number;
    nama: string;
    dasar_diketahui: boolean;
    total_pagu_utama: number;
    total_rincian_utama: number;
    sub_kegiatan: PerubahanSub[];
  }

  // Yang datang dari halaman Pergeseran dikembalikan ke sana untuk mencatatnya
  const kembali = $page.url.searchParams.get("ke") === "pergeseran"
    ? { href: `/anggaran/pergeseran?lihat=u${$page.url.searchParams.get("id")}`, setelah: "/anggaran/pergeseran?lihat=utama", label: "Pergeseran" }
    : { href: "/anggaran/uji-coba", setelah: "/anggaran/uji-coba", label: "Rekam & Uji Coba" };

  let data = $state<DaftarPerubahan | null>(null);
  let gagal = $state("");
  let sibuk = $state(false);
  let tampilUtama = $state(false);
  const dipilih = new SvelteSet<string>();

  const isi = (s: PerubahanSub) => (s.sub ? [s.sub, ...s.item] : s.item);
  const jumlah = (xs: Perubahan[], f: (p: Perubahan) => number) => xs.reduce((n, p) => n + f(p), 0);
  const selisih = (p: Perubahan) => p.nilai_uji - p.nilai_utama;

  let semua = $derived(data ? data.sub_kegiatan.flatMap(isi) : []);
  let hanyaUtama = $derived(semua.filter(p => p.asal === "utama"));
  let dariUji = $derived(semua.filter(p => p.asal !== "utama"));
  let perluDiputuskan = $derived(dariUji.filter(p => !p.disarankan));
  // Yang sudah dipilih tetap tampak walaupun kelompoknya disembunyikan
  const tampak = (p: Perubahan) => p.asal !== "utama" || tampilUtama || dipilih.has(p.kunci);
  let subTampil = $derived(data ? data.sub_kegiatan.filter(s => isi(s).some(tampak)) : []);

  let subDipilih = $derived(data ? data.sub_kegiatan.flatMap(s => s.sub && dipilih.has(s.sub.kunci) ? [s.sub] : []) : []);
  let itemDipilih = $derived(data ? data.sub_kegiatan.flatMap(s => s.item.filter(p => dipilih.has(p.kunci))) : []);
  let paguAkhir = $derived(data ? data.total_pagu_utama + jumlah(subDipilih, selisih) : 0);
  let rincianAkhir = $derived(data ? data.total_rincian_utama + jumlah(itemDipilih, selisih) : 0);

  onMount(async () => {
    try {
      data = await invoke<DaftarPerubahan>("get_perubahan_uji_coba", { id: Number($page.url.searchParams.get("id")) });
      pilihSaran();
      // Kalau hanya itu isinya, jangan tampilkan halaman yang tampak kosong
      tampilUtama = dariUji.length === 0;
    } catch(e) { gagal = String(e); }
  });

  function atur(ps: Perubahan[], nyala: boolean) {
    for (const p of ps) nyala ? dipilih.add(p.kunci) : dipilih.delete(p.kunci);
  }
  function pilihSaran() {
    dipilih.clear();
    atur(semua.filter(p => p.disarankan), true);
  }

  /** Sub kegiatan baru wajib ada sebelum itemnya, dan yang dihapus tidak menyisakan item. */
  function pilih(s: PerubahanSub, p: Perubahan, nyala: boolean) {
    atur([p], nyala);
    if (!s.sub || s.sub.jenis === "ubah") return;
    const baru = s.sub.jenis === "tambah";
    if (p === s.sub) {
      if (nyala !== baru) atur(s.item, nyala);
    } else if (nyala === baru) {
      atur([s.sub], nyala);
    }
  }

  function akhir(s: PerubahanSub) {
    const sub = s.sub && dipilih.has(s.sub.kunci) ? selisih(s.sub) : 0;
    return {
      pagu: s.pagu_utama + sub,
      rincian: s.rincian_utama + jumlah(s.item.filter(p => dipilih.has(p.kunci)), selisih),
    };
  }

  async function terapkan() {
    if (sibuk || !data) return;
    sibuk = true;
    try {
      const n = dipilih.size;
      const hasil = await invoke<HasilMuat>("terapkan_uji_coba", { id: data.uji_coba_id, pilihan: [...dipilih] });
      kabariHasilMuat(`${n} perubahan dari "${data.nama}" masuk ke anggaran utama`, hasil);
      await goto(kembali.setelah);
    } catch(e) { toast.error(String(e)); }
    finally { sibuk = false; }
  }

  const JENIS = {
    tambah: { label: "Tambah", warna: "var(--success)" },
    hapus: { label: "Hapus", warna: "var(--danger)" },
    ubah: { label: "Ubah", warna: "var(--accent)" },
  };
  const tanda = (n: number) => (n > 0 ? "+" : "") + formatRp(n);
</script>

{#snippet baris(s: PerubahanSub, p: Perubahan)}
  <label class="baris" class:terpilih={dipilih.has(p.kunci)}>
    <input type="checkbox" checked={dipilih.has(p.kunci)} disabled={sibuk}
      onchange={(e) => pilih(s, p, e.currentTarget.checked)} />
    <div class="tengah">
      <div>
        <span class="jenis" style="color:{JENIS[p.jenis].warna};">{JENIS[p.jenis].label}</span>
        {p === s.sub ? (p.jenis === "ubah" ? "Pagu dan keterangan sub kegiatan" : "Sub kegiatan ini") : p.label}
      </div>
      {#if p.rekening}<div class="kecil">{p.rekening}, {p.kelompok}</div>{/if}
      {#each p.perubahan as teks}<div class="kecil isi">{teks}</div>{/each}
      {#if p.asal === "keduanya" && data?.dasar_diketahui}
        <div class="kecil peringatan">Anggaran utama juga berubah sejak uji coba dibuat: {p.di_utama.join("; ")}. Centang untuk memakai isi uji coba.</div>
      {:else if p.asal === "utama"}
        <div class="kecil peringatan">Hanya berubah di anggaran utama: {p.di_utama.join("; ")}. Centang untuk mengembalikannya ke isi uji coba.</div>
      {/if}
      {#if p.jenis === "hapus" && p.realisasi > 0}
        <div class="kecil peringatan">Sudah ada realisasi {formatRp(p.realisasi)}</div>
      {/if}
    </div>
    <div class="angka">
      <div>{tanda(selisih(p))}</div>
      <div class="kecil">{formatRp(p.nilai_utama)} → {formatRp(p.nilai_uji)}</div>
    </div>
  </label>
{/snippet}

<div class="page-header">
  <div><a href={kembali.href} style="font-size:12px; color:var(--text-2);">← {kembali.label}</a></div>
  <h2>Terapkan {data ? `"${data.nama}"` : "uji coba"}</h2>
  <p>Pilih perubahan yang masuk ke anggaran utama. Yang tidak dicentang tetap seperti sekarang.</p>
</div>

{#if gagal}
  <div class="alert-error">{gagal}</div>
{:else if !data}
  <p style="font-size:13px; color:var(--text-2);">Memuat...</p>
{:else if semua.length === 0}
  <div class="card" style="padding:32px; text-align:center; font-size:13px; color:var(--text-2);">
    Isi "{data.nama}" sudah sama dengan anggaran utama.
  </div>
{:else}
  {#if !data.dasar_diketahui}
    <div class="penanda-uji-coba">
      Isi awal uji coba ini sudah tidak tersimpan, jadi tidak diketahui perubahan mana yang berasal dari anggaran utama. Pilih sendiri yang ingin dimasukkan.
    </div>
  {:else if perluDiputuskan.length > 0}
    <div class="penanda-uji-coba">
      {perluDiputuskan.length} perubahan belum dicentang karena perlu Anda putuskan, misalnya karena anggaran utama ikut berubah.
    </div>
  {/if}

  <div style="display:flex; gap:8px; align-items:center; margin-bottom:12px; flex-wrap:wrap;">
    <button class="btn btn-ghost" disabled={sibuk} onclick={() => atur(dariUji, true)}>Pilih semua dari uji coba</button>
    <button class="btn btn-ghost" disabled={sibuk} onclick={() => dipilih.clear()}>Kosongkan</button>
    {#if data.dasar_diketahui}
      <button class="btn btn-ghost" disabled={sibuk} onclick={pilihSaran}>Kembali ke pilihan awal</button>
    {/if}
    {#if hanyaUtama.length > 0}
      <label style="font-size:12px; color:var(--text-2); display:flex; gap:6px; align-items:center;">
        <input type="checkbox" bind:checked={tampilUtama} />
        Tampilkan {hanyaUtama.length} yang hanya berubah di anggaran utama
      </label>
    {/if}
  </div>

  {#each subTampil as s (s.kode)}
    {@const sesudah = akhir(s)}
    <div class="card" style="margin-bottom:12px; overflow:hidden;">
      <div class="kepala">
        <div style="flex:1; min-width:0;">
          <JalurKegiatan kode={s.kode} />
          <div class="kecil">{s.kode}</div>
          <div style="font-size:13px; font-weight:600; overflow-wrap:anywhere;">{s.uraian}</div>
        </div>
        <div class="angka">
          <div class="kecil">Setelah diterapkan</div>
          <div>rincian {formatRp(sesudah.rincian)}</div>
          <div class="kecil">pagu {formatRp(sesudah.pagu)}{#if sesudah.rincian - sesudah.pagu > 0.5}<span class="lebih">, lebih {formatRp(sesudah.rincian - sesudah.pagu)}</span>{/if}</div>
        </div>
      </div>
      {#each isi(s).filter(tampak) as p (p.kunci)}{@render baris(s, p)}{/each}
    </div>
  {/each}

  <div class="card kaki">
    <div style="flex:1;">
      <div style="font-size:13px; font-weight:600;">{dipilih.size} perubahan dipilih</div>
      <div class="kecil">Isi anggaran utama sekarang direkam dulu, jadi bisa dikembalikan.</div>
    </div>
    <div class="angka">
      <div class="kecil">Total rincian anggaran utama</div>
      <div>{formatRp(data.total_rincian_utama)} → <strong>{formatRp(rincianAkhir)}</strong></div>
      <div class="kecil">pagu {formatRp(data.total_pagu_utama)} → {formatRp(paguAkhir)}</div>
    </div>
    <button class="btn btn-primary" disabled={sibuk || dipilih.size === 0} onclick={terapkan}>
      {sibuk ? "Menerapkan..." : "Terapkan"}
    </button>
  </div>
{/if}

<style>
  .kepala { display: flex; gap: 16px; padding: 12px 16px; background: var(--surface-2); }
  .baris { display: flex; gap: 12px; align-items: flex-start; padding: 10px 16px; border-top: 1px solid var(--border); font-size: 13px; cursor: pointer; }
  .baris:not(.terpilih) .tengah > div:first-child { color: var(--text-2); }
  .baris input { margin-top: 4px; }
  .tengah { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .jenis { display: inline-block; min-width: 54px; font-size:12px; font-weight: 700; }
  .angka { text-align: right; font-size: 13px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .kecil { font-size:12px; color: var(--text-2); }
  .isi { color: var(--text); }
  .peringatan { color: var(--warning); }
  .lebih { color: var(--danger); }
  .kaki { position: sticky; bottom: 0; display: flex; align-items: center; gap: 20px; padding: 12px 16px; box-shadow: 0 -6px 16px #0003; }
</style>
