<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import { tanya } from "$lib/stores/confirm";
  import { formatRp, formatWaktu } from "$lib/format";
  import { tulisAngka } from "$lib/angka";
  import type { RuangKerja } from "$lib/stores/ruang-kerja";
  import type { Penetapan } from "$lib/tag";
  import Modal from "$lib/components/Modal.svelte";
  import InputRupiah from "$lib/components/InputRupiah.svelte";

  type Status = "belum_diinput" | "berbeda" | "hanya_sipd" | "selesai";
  interface Sisi { koefisien: string; harga: number; ppn: number; total: number; }
  interface Item {
    status: Status;
    dugaan: boolean;
    kode_rekening: string; uraian_rekening: string;
    sumber_dana: string; kelompok: string; keterangan: string;
    uraian: string; spesifikasi: string;
    rencana: Sisi | null;
    sipd: Sisi | null;
    beda: { isian: string; sipd: string; rencana: string }[];
  }
  interface Sub {
    kode: string; uraian: string;
    di_rencana: boolean;
    total_rencana: number;
    total_sipd: number | null;
    unggahan: { id: number; nama_berkas: string; waktu_ekspor: string; lebih_lama: number } | null;
    item: Item[];
  }
  interface Hasil { label_rencana: string; total_rencana: number; sub_kegiatan: Sub[]; }
  interface Berkas {
    path: string; nama: string; diubah: number | null;
    kode: string; uraian: string; total: number; jumlah_item: number;
    tersimpan: string | null; galat: string | null;
  }
  interface Pilihan { kunci: string; label: string; sumber: Record<string, unknown>; }

  let loading = $state(true);
  let memuat = $state(false);
  let tahun = $state(0);
  let anggaranId = $state<number | null>(null);
  let pilihan = $state<Pilihan[]>([]);
  let kunciRencana = $state("sekarang");
  let hasil = $state<Hasil | null>(null);
  let terbuka = $state<Set<string>>(new Set());
  let saring = $state<"perlu" | Status | "tanpa_data">("perlu");

  let berkas = $state<(Berkas & { waktu: string })[] | null>(null);
  let menyimpan = $state(false);

  let batasan = $state("");
  let rincianSipd = $state("");

  onMount(async () => {
    try {
      const aktif = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
      if (!aktif) return;
      tahun = aktif.tahun;
      const id = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: aktif.id })).id;
      const [penetapan, ruang] = await Promise.all([
        invoke<Penetapan[]>("get_penetapan", { anggaranId: id }),
        invoke<RuangKerja>("get_ruang_kerja", { anggaranId: id }),
      ]);
      const uji = ruang.uji_coba.find(u => u.id === ruang.uji_coba_aktif_id);
      const daftar: Pilihan[] = [{
        kunci: "sekarang",
        label: uji ? `Sekarang: uji coba ${uji.nama}` : "Sekarang: anggaran utama",
        sumber: { jenis: "sekarang", anggaran_id: id },
      }];
      if (uji) daftar.push({ kunci: "utama", label: "Anggaran utama", sumber: { jenis: "utama", anggaran_id: id } });
      for (const u of ruang.uji_coba.filter(u => u.id !== uji?.id))
        daftar.push({ kunci: `u${u.id}`, label: `Uji coba: ${u.nama}`, sumber: { jenis: "uji_coba", id: u.id } });
      for (const p of [...penetapan].reverse().filter(p => p.sampai_item))
        daftar.push({ kunci: `p${p.id}`, label: `Tag ${p.nama}${p.nomor ? " " + p.nomor : ""}`, sumber: { jenis: "penetapan", id: p.id } });
      for (const r of ruang.rekam.filter(r => !penetapan.some(p => p.rekam_id === r.id)))
        daftar.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan ?? "(tanpa pesan)"} — ${formatWaktu(r.created_at)}`, sumber: { jenis: "rekam", id: r.id } });
      pilihan = daftar;
      anggaranId = id;
      await cocokkan();
    } catch (e) {
      toast.error(String(e));
    } finally {
      loading = false;
    }
  });

  async function cocokkan() {
    const p = pilihan.find(p => p.kunci === kunciRencana);
    if (!p) return;
    memuat = true;
    try {
      hasil = await invoke<Hasil>("cocokkan_sipd", { rencana: p.sumber });
    } catch (e) {
      hasil = null;
      toast.error(String(e));
    } finally {
      memuat = false;
    }
  }

  // ─── Unggah
  /** Waktu setempat dalam bentuk isian datetime-local. */
  function isianWaktu(ms: number | null) {
    if (ms === null) return "";
    const d = new Date(ms);
    return new Date(ms - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
  }

  async function pilihBerkas() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const paths = await open({ multiple: true, filters: [{ name: "Excel SIPD", extensions: ["xlsx"] }] });
      if (!paths?.length) return;
      const periksa = await invoke<Berkas[]>("periksa_ekspor_sipd", { anggaranId, paths });
      berkas = periksa.map(b => ({ ...b, waktu: isianWaktu(b.diubah) }));
    } catch (e) {
      toast.error(String(e), 10000);
    }
  }

  let berkasBaik = $derived((berkas ?? []).filter(b => !b.galat));

  async function simpan() {
    menyimpan = true;
    try {
      const n = await invoke<number>("simpan_ekspor_sipd", {
        anggaranId, berkas: berkasBaik.map(b => ({ path: b.path, waktu_ekspor: b.waktu })),
      });
      const kode = berkasBaik.map(b => b.kode);
      berkas = null;
      await cocokkan();
      // Langsung tunjukkan sub kegiatan yang baru diunggah
      terbuka = new Set(kode.length <= 3 ? (hasil?.sub_kegiatan ?? []).filter(s => kode.some(k => samaKode(k, s.kode))).map(s => s.kode) : []);
      toast.success(`${n} ekspor SIPD tersimpan`);
    } catch (e) {
      toast.error(String(e), 10000);
    } finally {
      menyimpan = false;
    }
  }

  const samaKode = (a: string, b: string) => {
    const k = (s: string) => s.split(".").map(Number).join(".");
    return k(a) === k(b);
  };

  async function hapus(s: Sub) {
    if (!s.unggahan) return;
    const sisa = s.unggahan.lebih_lama ? " Ekspor sebelumnya akan dipakai lagi." : "";
    if (!(await tanya(`Hapus ekspor SIPD ${s.kode} dari ${tulisWaktu(s.unggahan.waktu_ekspor)}? Rencana tidak berubah.${sisa}`))) return;
    try {
      await invoke("hapus_ekspor_sipd", { id: s.unggahan.id });
      await cocokkan();
      toast.success("Ekspor SIPD dihapus");
    } catch (e) {
      toast.error(String(e));
    }
  }

  function tulisWaktu(s: string) {
    return new Date(s).toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
  }

  // ─── Tampilan
  const STATUS: Record<Status, { label: string; warna: string }> = {
    belum_diinput: { label: "Belum diinput", warna: "var(--danger)" },
    berbeda: { label: "Berbeda", warna: "var(--warning)" },
    hanya_sipd: { label: "Hanya di SIPD", warna: "var(--accent)" },
    selesai: { label: "Selesai", warna: "var(--success)" },
  };

  let semua = $derived(hasil?.sub_kegiatan ?? []);
  let berdata = $derived(semua.filter(s => s.unggahan));
  let tanpaData = $derived(semua.filter(s => !s.unggahan));
  let semuaItem = $derived(berdata.flatMap(s => s.item));
  const hitung = (item: Item[], st: Status) => item.filter(i => i.status === st).length;

  let cip = $derived([
    { kunci: "perlu" as const, label: "Perlu dikerjakan", jumlah: semuaItem.filter(i => i.status !== "selesai").length },
    ...(Object.keys(STATUS) as Status[]).map(k => ({ kunci: k, label: STATUS[k].label, jumlah: hitung(semuaItem, k) })),
    { kunci: "tanpa_data" as const, label: "Sub kegiatan belum ada data", jumlah: tanpaData.length },
  ]);

  const itemTampil = (s: Sub) =>
    s.item.filter(i => saring === "perlu" ? i.status !== "selesai" : i.status === saring);
  let subTampil = $derived(
    saring === "tanpa_data" ? tanpaData : saring === "perlu" ? berdata : berdata.filter(s => itemTampil(s).length > 0),
  );

  /** Item berurutan yang rekeningnya sama ditulis di bawah satu judul. */
  function perRekening(item: Item[]) {
    const grup: { kode: string; uraian: string; item: Item[] }[] = [];
    for (const i of item) {
      if (grup.at(-1)?.kode !== i.kode_rekening) grup.push({ kode: i.kode_rekening, uraian: i.uraian_rekening, item: [] });
      grup.at(-1)!.item.push(i);
    }
    return grup;
  }

  function ringkas(s: Sub) {
    const bagian = (["belum_diinput", "berbeda", "hanya_sipd"] as Status[])
      .map(k => [hitung(s.item, k), STATUS[k].label.replace(/^./, h => h.toLowerCase())] as const)
      .filter(([n]) => n);
    return bagian.length ? bagian.map(([n, l]) => `${n} ${l}`).join(", ") : `semua ${s.item.length} item selesai`;
  }

  function selisih(n: number) {
    return Math.abs(n) < 0.5 ? "sama" : `${n > 0 ? "+" : "−"}${formatRp(Math.abs(n))}`;
  }

  function toggle(kode: string) {
    const s = new Set(terbuka);
    s.has(kode) ? s.delete(kode) : s.add(kode);
    terbuka = s;
  }

  // ─── Cek cepat
  let cek = $derived.by(() => {
    if (!hasil) return [];
    const rencana = hasil.total_rencana;
    const baris: { teks: string; nilai: string; perlu: boolean }[] = [];
    const tambah = (teks: string, n: number) => baris.push({ teks, nilai: selisih(n), perlu: Math.abs(n) >= 0.5 });
    if (batasan && rincianSipd) tambah("Sisa batasan pagu yang belum dirinci di SIPD", Number(batasan) - Number(rincianSipd));
    if (batasan) tambah("Rencana dibanding batasan pagu", rencana - Number(batasan));
    if (rincianSipd) {
      const beda = rencana - Number(rincianSipd);
      tambah("Rencana dibanding total rincian di SIPD", beda);
      if (berdata.length && Math.abs(beda) >= 0.5) {
        const terunggah = berdata.reduce((n, s) => n + s.total_rencana - (s.total_sipd ?? 0), 0);
        tambah("  dari sub kegiatan yang sudah diunggah", terunggah);
        tambah("  dari sub kegiatan yang belum diunggah", beda - terunggah);
      }
    }
    return baris;
  });
</script>

{#snippet nilai(s: Sisi | null)}
  {#if s}
    <div class="total">{formatRp(s.total)}</div>
    <div class="kecil">{s.koefisien} × {tulisAngka(s.harga)}{s.ppn ? ` + PPN ${tulisAngka(s.ppn)}%` : ""}</div>
  {:else}
    <div class="kecil">tidak ada</div>
  {/if}
{/snippet}

<div class="page-header">
  <div><a href="/anggaran/bandingkan" style="font-size:12px; color:var(--text-3); text-decoration:none;">← Bandingkan</a></div>
  <h2>Cocokkan dengan SIPD</h2>
  <p>Isi SIPD menurut ekspor Excel-nya, dibandingkan dengan rencana per item</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if anggaranId === null}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  <div class="card" style="padding:16px; margin-bottom:12px; display:flex; gap:12px; align-items:flex-end; flex-wrap:wrap;">
    <div style="flex:1; min-width:260px;">
      <label for="pilih-rencana" class="label" style="display:block; margin-bottom:4px;">Rencana yang dicocokkan</label>
      <select id="pilih-rencana" class="input" bind:value={kunciRencana} onchange={cocokkan} disabled={memuat}>
        {#each pilihan as p (p.kunci)}<option value={p.kunci}>{p.label}</option>{/each}
      </select>
    </div>
    <button class="btn btn-primary" onclick={pilihBerkas}>Unggah ekspor SIPD</button>
  </div>

  {#if hasil}
    <div class="card" style="padding:16px; margin-bottom:16px;">
      <div style="font-size:13px; font-weight:600;">Cek cepat tanpa unggah</div>
      <div class="kecil" style="margin-bottom:10px;">Salin dua angka dari halaman SIPD. Total rencana: <strong>{formatRp(hasil.total_rencana)}</strong>.</div>
      <div style="display:flex; gap:12px; flex-wrap:wrap;">
        <div style="flex:0 1 240px;">
          <label for="cek-batasan" class="label" style="display:block; margin-bottom:4px;">Batasan pagu di SIPD</label>
          <InputRupiah id="cek-batasan" bind:value={batasan} placeholder="0" />
        </div>
        <div style="flex:0 1 240px;">
          <label for="cek-rincian" class="label" style="display:block; margin-bottom:4px;">Total rincian di SIPD</label>
          <InputRupiah id="cek-rincian" bind:value={rincianSipd} placeholder="0" />
        </div>
      </div>
      {#if cek.length}
        <dl class="cek">
          {#each cek as c}
            <dt class:anak={c.teks.startsWith(" ")}>{c.teks.trim()}</dt>
            <dd style="color:{c.perlu ? 'var(--warning)' : 'var(--success)'};">{c.nilai}</dd>
          {/each}
        </dl>
      {/if}
    </div>

    {#if berdata.length === 0}
      <div class="card" style="padding:40px; text-align:center; font-size:13px; color:var(--text-2);">
        <p style="margin-bottom:4px;">Belum ada ekspor SIPD untuk tahun {tahun}.</p>
        <p>Di SIPD, unduh Excel RKA-Belanja sub kegiatan yang ingin dicek, lalu unggah di sini. Boleh beberapa sekaligus.</p>
      </div>
    {:else}
      <div class="saringan">
        {#each cip as c (c.kunci)}
          <button class="cip" class:aktif={saring === c.kunci} aria-pressed={saring === c.kunci}
            disabled={c.jumlah === 0 && saring !== c.kunci} onclick={() => saring = c.kunci}>{c.label} <span>{c.jumlah}</span></button>
        {/each}
      </div>

      {#if saring === "tanpa_data"}
        <p class="kecil" style="margin-bottom:8px;">Ekspornya belum diunggah, jadi belum diketahui sama atau tidak dengan SIPD.</p>
      {/if}

      <div style="display:flex; flex-direction:column; gap:8px;">
        {#each subTampil as s (s.kode)}
          {@const buka = terbuka.has(s.kode)}
          <div class="card" style="overflow:hidden;">
            <div class="kepala-sub">
              <button class="buka" onclick={() => toggle(s.kode)} aria-expanded={buka} disabled={!s.unggahan}>
                <span class="panah">{s.unggahan ? (buka ? "▾" : "▸") : ""}</span>
                <span style="min-width:0;">
                  <span class="kode">{s.kode}</span>
                  <span class="nama">{s.uraian}</span>
                  <span class="kecil" style="display:block;">
                    {#if s.unggahan}
                      {ringkas(s)} · ekspor {tulisWaktu(s.unggahan.waktu_ekspor)}{s.di_rencana ? "" : " · tidak ada di rencana"}
                    {:else}
                      Belum ada data SIPD
                    {/if}
                  </span>
                </span>
              </button>
              <div class="angka"><div class="kecil">Di SIPD</div>{s.total_sipd === null ? "—" : formatRp(s.total_sipd)}</div>
              <div class="angka"><div class="kecil">Rencana</div>{formatRp(s.total_rencana)}</div>
              <div class="angka"><div class="kecil">Selisih</div>{s.total_sipd === null ? "—" : selisih(s.total_rencana - s.total_sipd)}</div>
            </div>
            {#if buka && s.unggahan}
              {#each perRekening(itemTampil(s)) as g}
                <div class="rekening">{g.kode} — {g.uraian}</div>
                {#each g.item as i}
                  <div class="item">
                    <div style="min-width:0;">
                      <div class="uraian">{i.uraian}{#if i.spesifikasi && i.spesifikasi !== "-"}<span class="kecil"> ({i.spesifikasi})</span>{/if}</div>
                      <div class="kecil"># {i.kelompok} › {i.keterangan}{i.sumber_dana ? ` · ${i.sumber_dana}` : ""}</div>
                      {#each i.beda as b}
                        <div class="beda">{b.isian}: di SIPD {b.sipd}, rencana <strong>{b.rencana}</strong></div>
                      {/each}
                      {#if i.dugaan}<div class="kecil">Dipasangkan karena mirip. Periksa apakah memang item yang sama.</div>{/if}
                    </div>
                    <div class="angka">{@render nilai(i.sipd)}</div>
                    <div class="angka">{@render nilai(i.rencana)}</div>
                    <div class="status" style="color:{STATUS[i.status].warna};">{STATUS[i.status].label}</div>
                  </div>
                {/each}
              {:else}
                <div class="kosong">Semua item di sub kegiatan ini sudah sama dengan SIPD.</div>
              {/each}
              <div class="kaki">
                <span class="kecil">{s.unggahan.nama_berkas}</span>
                <button class="btn btn-ghost" style="font-size:11px;" onclick={() => hapus(s)}>Hapus ekspor ini</button>
              </div>
            {/if}
          </div>
        {/each}
      </div>
      <p class="kecil" style="margin-top:10px;">
        Realisasi dan jenis pengelompokan tidak ada di ekspor SIPD, jadi tidak ikut dicocokkan.
      </p>
    {/if}
  {/if}
{/if}

<Modal open={berkas !== null} judul="Unggah ekspor SIPD" lebar={720} onclose={() => berkas = null}>
  <p class="kecil" style="margin-bottom:12px;">
    Rencana tidak berubah. Waktu ekspor diisi dari waktu berkas; ubah bila tidak tepat, karena yang dipakai adalah ekspor terbaru.
  </p>
  <div style="display:flex; flex-direction:column; gap:8px; margin-bottom:16px;">
    {#each berkas ?? [] as b (b.path)}
      <div class="card" style="padding:12px 14px; {b.galat ? 'border-color:var(--danger);' : ''}">
        {#if b.galat}
          <div class="uraian">{b.nama}</div>
          <div style="font-size:12px; color:var(--danger);">Tidak disimpan. {b.galat}</div>
        {:else}
          <div style="display:flex; gap:16px; align-items:flex-start;">
            <div style="flex:1; min-width:0;">
              <div class="kode">{b.kode}</div>
              <div class="uraian">{b.uraian}</div>
              <div class="kecil">{b.jumlah_item} item, {formatRp(b.total)}. Semua jumlahnya cocok.</div>
              {#if b.tersimpan && b.waktu && b.waktu < b.tersimpan}
                <div class="beda">Lebih lama dari ekspor yang sudah ada ({tulisWaktu(b.tersimpan)}), jadi tidak akan dipakai.</div>
              {/if}
            </div>
            <label style="flex:0 0 210px;">
              <span class="label" style="display:block; margin-bottom:4px;">Waktu ekspor</span>
              <input class="input" type="datetime-local" bind:value={b.waktu} />
              {#if b.waktu}<span class="kecil">{tulisWaktu(b.waktu)}</span>{/if}
            </label>
          </div>
        {/if}
      </div>
    {/each}
  </div>
  <div style="display:flex; justify-content:flex-end; gap:8px;">
    <button class="btn btn-ghost" onclick={() => berkas = null}>Batal</button>
    <button class="btn btn-primary" onclick={simpan} disabled={menyimpan || berkasBaik.length === 0 || berkasBaik.some(b => !b.waktu)}>
      Simpan {berkasBaik.length} ekspor
    </button>
  </div>
</Modal>

<style>
  .kecil { font-size: 11px; font-weight: 400; color: var(--text-3); }
  .cek { display: grid; grid-template-columns: max-content max-content; gap: 4px 24px; margin-top: 12px; font-size: 12px; }
  .cek dt { color: var(--text-2); }
  .cek dt.anak { padding-left: 16px; }
  .cek dd { text-align: right; font-weight: 600; font-variant-numeric: tabular-nums; }
  .saringan { display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 12px; }
  .cip {
    background: var(--surface); color: var(--text-2); border: 1px solid var(--border); border-radius: 999px;
    padding: 5px 12px; font: inherit; font-size: 12px; cursor: pointer;
  }
  .cip span { color: var(--text-3); font-variant-numeric: tabular-nums; }
  .cip.aktif { background: var(--accent); border-color: var(--accent); color: var(--on-accent); font-weight: 600; }
  .cip.aktif span { color: inherit; }
  .cip:disabled { opacity: 0.5; cursor: default; }
  .kepala-sub, .item { display: grid; align-items: start; gap: 12px; padding: 10px 14px; }
  .kepala-sub { grid-template-columns: minmax(0, 1fr) 130px 130px 130px; font-size: 13px; font-weight: 600; }
  .item { grid-template-columns: minmax(0, 1fr) 170px 170px 96px; border-top: 1px solid var(--border); font-size: 12px; padding-left: 34px; }
  .buka {
    display: flex; gap: 6px; text-align: left; background: none; border: none; padding: 0; min-width: 0;
    font: inherit; color: var(--text); cursor: pointer;
  }
  .buka:disabled { cursor: default; }
  .panah { flex: 0 0 14px; color: var(--text-3); font-size: 11px; line-height: 20px; }
  .kode { font-size: 12px; font-weight: 400; font-family: monospace; color: var(--text-3); }
  .nama { display: block; }
  .angka { text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .total { font-weight: 600; }
  .status { text-align: right; font-size: 11px; font-weight: 700; }
  .rekening { padding: 6px 14px 6px 34px; border-top: 1px solid var(--border); background: var(--surface-2); font-size: 11px; font-weight: 600; color: var(--text-2); }
  .uraian { font-size: 12px; font-weight: 600; color: var(--text); overflow-wrap: anywhere; }
  .beda { font-size: 11px; color: var(--warning); }
  .kosong { padding: 16px 34px; border-top: 1px solid var(--border); font-size: 12px; color: var(--text-2); }
  .kaki { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 8px 14px 8px 34px; border-top: 1px solid var(--border); }
</style>
