<script lang="ts">
  import { tanya } from "$lib/stores/confirm";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { toast } from "$lib/stores/toast";
  import Modal from "$lib/components/Modal.svelte";

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  interface Anggaran { id: number; tahun_anggaran_id: number; tahap: string; }
  interface AnggaranSubKegiatan {
    id: number;
    anggaran_id: number;
    master_sub_kegiatan_id: number;
    pagu: number;
    sumber_dana_id: number | null;
    lokasi: string | null;
    waktu_pelaksanaan: string | null;
    keluaran: string | null;
    target_keluaran: string | null;
    bebas_shs: boolean;
  }
  interface RingkasanSub {
    anggaran_sub_kegiatan_id: number;
    kode: string;
    uraian: string;
    total_rincian: number;
    total_realisasi: number;
    jumlah_item: number;
    item_belum_resmi: number;
  }
  interface MasterSubKegiatan { id: number; kode: string; uraian: string; aktif: boolean; master_kegiatan_id: number; }
  interface Penetapan { id: number; jenis: string; nomor: string | null; tanggal: string | null; created_at: string; rekam_id: number | null; }
  interface Rekam { id: number; jenis: string; pesan: string; created_at: string; }
  type Sumber =
    | { jenis: "sekarang"; anggaran_id: number }
    | { jenis: "rekam"; id: number }
    | { jenis: "penetapan"; id: number };
  interface PilihanSumber { kunci: string; label: string; sumber: Sumber; bisa: boolean; }
  interface GrupSumber { tahun: number; pilihan: PilihanSumber[]; }
  interface SubPratinjau {
    master_sub_kegiatan_id: number; kode: string; uraian: string;
    pagu: number; total_rincian: number; jumlah_item: number;
    sudah_ada: boolean; sudah_berisi: boolean;
  }
  interface HasilSalin {
    sub_disalin: number; sub_dilewati: string[];
    item_disalin: number; item_harga_berubah: number; item_tanpa_shs: number;
  }

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let semuaTahun = $state<TahunAnggaran[]>([]);
  let anggaran = $state<Anggaran | null>(null);
  let askList = $state<AnggaranSubKegiatan[]>([]);
  let ringkasan = $state<Record<number, RingkasanSub>>({});
  let mskAktif = $state<MasterSubKegiatan[]>([]);
  let loading = $state(true);
  let submitting = $state(false);
  let showForm = $state(false);
  let formMskId = $state<number | null>(null);
  let formPagu = $state("");

  onMount(async () => {
    try {
      semuaTahun = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = semuaTahun.find(t => t.aktif) || null;
      if (tahunAktif) {
        anggaran = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: tahunAktif.id });
        if (anggaran) await muat();
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  async function muat() {
    if (!anggaran) return;
    const [asks, ringk, msk] = await Promise.all([
      invoke<AnggaranSubKegiatan[]>("get_anggaran_sub_kegiatan", { anggaranId: anggaran.id }),
      invoke<RingkasanSub[]>("get_ringkasan_sub_kegiatan", { anggaranId: anggaran.id }),
      invoke<MasterSubKegiatan[]>("get_master_sub_kegiatan_aktif"),
    ]);
    ringkasan = Object.fromEntries(ringk.map(r => [r.anggaran_sub_kegiatan_id, r]));
    // Urutkan sesuai kode sub kegiatan
    askList = [...asks].sort((a, b) => (ringkasan[a.id]?.kode ?? "").localeCompare(ringkasan[b.id]?.kode ?? ""));
    mskAktif = msk;
  }

  let mskBelumDitambah = $derived(
    mskAktif.filter(m => !askList.some(a => a.master_sub_kegiatan_id === m.id))
  );
  let totalPagu = $derived(askList.reduce((s, a) => s + a.pagu, 0));
  let totalRincian = $derived(askList.reduce((s, a) => s + (ringkasan[a.id]?.total_rincian ?? 0), 0));

  async function tambah() {
    if (!anggaran || !formMskId) return;
    submitting = true;
    try {
      await invoke("tambah_anggaran_sub_kegiatan", {
        input: { anggaran_id: anggaran.id, master_sub_kegiatan_id: formMskId, pagu: parseFloat(formPagu) || 0 }
      });
      formMskId = null; formPagu = ""; showForm = false;
      await muat();
      toast.success("Sub kegiatan ditambahkan");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  // ─── Edit pagu inline
  let editPaguId = $state<number | null>(null);
  let editPaguNilai = $state("");

  function mulaiEditPagu(ask: AnggaranSubKegiatan) {
    editPaguId = ask.id;
    editPaguNilai = String(ask.pagu);
  }

  async function simpanPagu(ask: AnggaranSubKegiatan) {
    const pagu = parseFloat(editPaguNilai);
    if (isNaN(pagu) || pagu < 0) { toast.error("Pagu tidak valid"); return; }
    submitting = true;
    try {
      // Command meng-update semua kolom, jadi kirim ulang nilai yang sudah ada
      await invoke("update_anggaran_sub_kegiatan", {
        id: ask.id, pagu,
        sumberDanaId: ask.sumber_dana_id, lokasi: ask.lokasi,
        waktuPelaksanaan: ask.waktu_pelaksanaan, keluaran: ask.keluaran, targetKeluaran: ask.target_keluaran,
      });
      editPaguId = null;
      await muat();
      toast.success("Pagu diperbarui");
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapus(ask: AnggaranSubKegiatan) {
    const r = ringkasan[ask.id];
    if (r && r.jumlah_item > 0) {
      toast.error(`Sub kegiatan masih berisi ${r.jumlah_item} item. Kosongkan rinciannya dulu.`);
      return;
    }
    if (!(await tanya(`Hapus "${r?.uraian ?? "sub kegiatan ini"}" dari anggaran?`))) return;
    try {
      await invoke("hapus_anggaran_sub_kegiatan", { id: ask.id });
      await muat();
      toast.success("Sub kegiatan dihapus");
    } catch(e) { toast.error(String(e)); }
  }

  // ─── Salin dari tahun lain
  let showSalin = $state(false);
  let grupSumber = $state<GrupSumber[]>([]);
  let kunciSumber = $state("");
  let pratinjau = $state<{ label: string; penuh: boolean; sub_kegiatan: SubPratinjau[] } | null>(null);
  let dipilih = $state<Set<number>>(new Set());
  let salinPagu = $state(true);
  let sesuaikanHarga = $state(true);
  let memuatSalin = $state(false);
  let hasilSalin = $state<HasilSalin | null>(null);

  function waktuLokal(s: string) {
    const d = new Date(s.replace(" ", "T") + "Z");
    return isNaN(d.getTime()) ? s : d.toLocaleDateString("id-ID", { dateStyle: "medium" });
  }

  async function bukaSalin() {
    if (!anggaran || !tahunAktif) return;
    showSalin = true;
    hasilSalin = null;
    pratinjau = null;
    memuatSalin = true;
    try {
      const grup: GrupSumber[] = [];
      // Tahun terbaru dulu, tanpa tahun aktif
      for (const t of [...semuaTahun].filter(t => t.id !== tahunAktif!.id).sort((a, b) => b.tahun - a.tahun)) {
        const ang = await invoke<Anggaran>("get_anggaran", { tahunAnggaranId: t.id });
        const [pen, rek] = await Promise.all([
          invoke<Penetapan[]>("get_penetapan", { anggaranId: ang.id }),
          invoke<Rekam[]>("get_rekam", { anggaranId: ang.id }),
        ]);
        const pilihan: PilihanSumber[] = [];
        for (const p of [...pen].reverse()) {
          const nama = `${p.jenis}${p.nomor ? " " + p.nomor : ""}`;
          pilihan.push({
            kunci: `p${p.id}`, sumber: { jenis: "penetapan", id: p.id }, bisa: p.rekam_id !== null,
            label: `${nama} — ${p.tanggal || waktuLokal(p.created_at)}${p.rekam_id === null ? " (format lama, tidak bisa disalin)" : ""}`,
          });
        }
        pilihan.push({ kunci: `s${ang.id}`, label: `Kondisi terakhir ${t.tahun}`, sumber: { jenis: "sekarang", anggaran_id: ang.id }, bisa: true });
        for (const r of rek.filter(r => r.jenis !== "penetapan")) {
          pilihan.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan} — ${waktuLokal(r.created_at)}`, sumber: { jenis: "rekam", id: r.id }, bisa: true });
        }
        grup.push({ tahun: t.tahun, pilihan });
      }
      grupSumber = grup;
      // Default: penetapan terakhir yang bisa disalin dari tahun terdekat, atau kondisi terakhirnya
      const awal = grup[0]?.pilihan.find(p => p.bisa);
      kunciSumber = awal?.kunci ?? "";
      if (awal) await muatPratinjau();
    } catch(e) { toast.error(String(e)); }
    finally { memuatSalin = false; }
  }

  function cariPilihan(kunci: string) {
    for (const g of grupSumber) for (const p of g.pilihan) if (p.kunci === kunci) return p;
    return undefined;
  }

  async function muatPratinjau() {
    const p = cariPilihan(kunciSumber);
    if (!p || !anggaran) return;
    memuatSalin = true;
    try {
      pratinjau = await invoke("pratinjau_salin", { sumber: p.sumber, anggaranTujuanId: anggaran.id });
      // Centang otomatis yang berisi dan belum terisi di tahun ini
      dipilih = new Set(pratinjau!.sub_kegiatan.filter(s => !s.sudah_berisi && s.jumlah_item > 0).map(s => s.master_sub_kegiatan_id));
    } catch(e) { toast.error(String(e)); }
    finally { memuatSalin = false; }
  }

  function toggleSub(id: number) {
    const s = new Set(dipilih);
    s.has(id) ? s.delete(id) : s.add(id);
    dipilih = s;
  }

  async function jalankanSalin() {
    const p = cariPilihan(kunciSumber);
    if (!p || !anggaran || dipilih.size === 0) return;
    submitting = true;
    try {
      hasilSalin = await invoke<HasilSalin>("salin_anggaran", {
        opsi: {
          sumber: p.sumber, anggaran_tujuan_id: anggaran.id,
          master_sub_kegiatan_ids: [...dipilih],
          salin_pagu: salinPagu, sesuaikan_harga: sesuaikanHarga,
        },
      });
      await muat();
      toast.success(`${hasilSalin.sub_disalin} sub kegiatan · ${hasilSalin.item_disalin} item disalin`);
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  let ringkasanPilih = $derived.by(() => {
    if (!pratinjau) return { sub: 0, item: 0, total: 0 };
    const s = pratinjau.sub_kegiatan.filter(x => dipilih.has(x.master_sub_kegiatan_id));
    return { sub: s.length, item: s.reduce((a, x) => a + x.jumlah_item, 0), total: s.reduce((a, x) => a + x.total_rincian, 0) };
  });

  function formatRp(n: number) {
    return new Intl.NumberFormat("id-ID", { style:"currency", currency:"IDR", minimumFractionDigits:0, maximumFractionDigits:0 }).format(n);
  }
  function persen(rincian: number, pagu: number) {
    if (pagu <= 0) return rincian > 0 ? 100 : 0;
    return Math.min(100, (rincian / pagu) * 100);
  }
</script>

<div class="page-header">
  <div><a href="/anggaran" style="font-size:12px; color:var(--text-3); text-decoration:none;">← Anggaran</a></div>
  <h2>Rincian Belanja</h2>
  <p>Sub kegiatan tahun {tahunAktif?.tahun ?? ""} dan rinciannya</p>
</div>

{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif || !anggaran}
  <div class="card" style="padding:48px; text-align:center;">
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  <!-- Ringkasan + aksi -->
  <div style="display:flex; align-items:flex-end; justify-content:space-between; gap:16px; margin-bottom:16px; flex-wrap:wrap;">
    <div style="display:flex; gap:28px; flex-wrap:wrap;">
      <div><div class="kecil">Total pagu</div><div class="angka-besar">{formatRp(totalPagu)}</div></div>
      <div><div class="kecil">Total rincian</div><div class="angka-besar">{formatRp(totalRincian)}</div></div>
      <div>
        <div class="kecil">{totalRincian > totalPagu ? "Melebihi pagu" : "Sisa pagu"}</div>
        <div class="angka-besar" style="color:{totalRincian > totalPagu ? '#dc2626' : 'var(--text)'};">{formatRp(Math.abs(totalPagu - totalRincian))}</div>
      </div>
    </div>
    <div style="display:flex; gap:8px;">
      {#if semuaTahun.length > 1}
        <button onclick={bukaSalin} class="btn btn-ghost" style="font-size:12px;">⎘ Salin dari tahun lain</button>
      {/if}
      <button onclick={() => showForm = !showForm} class="btn btn-primary" style="font-size:12px;">+ Tambah Sub Kegiatan</button>
    </div>
  </div>

  {#if showForm}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent);">
      <div style="font-size:12px; font-weight:600; margin-bottom:12px;">Tambah Sub Kegiatan</div>
      {#if mskBelumDitambah.length === 0}
        <p style="font-size:12px; color:var(--text-3); margin:0;">Semua sub kegiatan aktif sudah ditambahkan. Tambah di <a href="/master-data">Master Data</a>.</p>
      {:else}
        <div style="display:flex; gap:10px; flex-wrap:wrap; align-items:flex-end;">
          <div style="flex:2; min-width:240px;">
            <label for="f-msk" class="label" style="display:block; margin-bottom:4px;">Sub Kegiatan</label>
            <select id="f-msk" class="input" bind:value={formMskId}>
              <option value={null}>Pilih sub kegiatan...</option>
              {#each mskBelumDitambah as m}
                <option value={m.id}>{m.kode} — {m.uraian}</option>
              {/each}
            </select>
          </div>
          <div style="flex:0 0 180px;">
            <label for="f-pagu" class="label" style="display:block; margin-bottom:4px;">Pagu (Rp)</label>
            <input id="f-pagu" class="input" type="number" bind:value={formPagu} placeholder="0"
              onkeydown={(e) => { if (e.key === 'Enter') tambah(); }} />
          </div>
          <div style="display:flex; gap:8px;">
            <button onclick={tambah} disabled={submitting || !formMskId} class="btn btn-primary">Simpan</button>
            <button onclick={() => showForm = false} class="btn btn-ghost">Batal</button>
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#if askList.length === 0}
    <div class="card" style="padding:48px; text-align:center;">
      <p style="font-size:13px; color:var(--text-3); margin-bottom:16px;">Belum ada sub kegiatan di tahun {tahunAktif.tahun}.</p>
      <div style="display:flex; gap:8px; justify-content:center;">
        {#if semuaTahun.length > 1}
          <button onclick={bukaSalin} class="btn btn-primary">⎘ Salin dari tahun lain</button>
        {/if}
        <button onclick={() => showForm = true} class="btn btn-ghost">+ Tambah manual</button>
      </div>
    </div>
  {:else}
    <div style="display:flex; flex-direction:column; gap:8px;">
      {#each askList as ask (ask.id)}
        {@const r = ringkasan[ask.id]}
        {@const rincian = r?.total_rincian ?? 0}
        {@const lebih = rincian > ask.pagu + 0.5}
        <div class="card" style="padding:14px 16px;">
          <div style="display:flex; align-items:center; gap:16px;">
            <a href="/anggaran/sub/{ask.id}" style="flex:1; min-width:0; text-decoration:none; color:inherit;">
              <div style="font-size:12px; font-family:monospace; color:var(--text-3);">{r?.kode ?? ask.master_sub_kegiatan_id}</div>
              <div style="font-size:13px; font-weight:600; color:var(--text);">{r?.uraian ?? "—"}</div>
              <div style="font-size:11px; color:var(--text-3); margin-top:3px; display:flex; gap:8px; flex-wrap:wrap;">
                <span>{r?.jumlah_item ?? 0} item</span>
                {#if ask.bebas_shs}
                  <span>· tanpa SHS (input bebas)</span>
                {:else if r && r.item_belum_resmi > 0}
                  <span style="color:#b45309;">· ⚠ {r.item_belum_resmi} item belum SHS resmi</span>
                {/if}
                {#if r && r.total_realisasi > 0}<span>· realisasi {formatRp(r.total_realisasi)}</span>{/if}
                {#if ask.keluaran}<span>· {ask.keluaran}</span>{/if}
              </div>
            </a>

            <div style="width:300px; flex-shrink:0;">
              {#if editPaguId === ask.id}
                <div style="display:flex; gap:6px; align-items:center; justify-content:flex-end;">
                  <!-- svelte-ignore a11y_autofocus -->
                  <input
                    class="input" type="number" style="width:160px; text-align:right;" autofocus
                    bind:value={editPaguNilai}
                    onkeydown={(e) => { if (e.key === 'Enter') simpanPagu(ask); if (e.key === 'Escape') editPaguId = null; }}
                  />
                  <button onclick={() => simpanPagu(ask)} disabled={submitting} class="btn btn-primary" style="font-size:11px;">Simpan</button>
                  <button onclick={() => editPaguId = null} class="btn btn-ghost" style="font-size:11px;">Batal</button>
                </div>
              {:else}
                <div style="display:flex; justify-content:space-between; align-items:baseline; font-size:12px; margin-bottom:4px;">
                  <span style="font-weight:700; color:{lebih ? '#dc2626' : 'var(--text)'};">{formatRp(rincian)}</span>
                  <button onclick={() => mulaiEditPagu(ask)} title="Klik untuk ubah pagu" class="tombol-pagu">
                    dari {formatRp(ask.pagu)} ✎
                  </button>
                </div>
                <div class="bar"><div class="isi" style="width:{persen(rincian, ask.pagu)}%; background:{lebih ? '#dc2626' : 'var(--accent)'};"></div></div>
                <div style="font-size:11px; color:{lebih ? '#dc2626' : 'var(--text-3)'}; margin-top:3px; text-align:right;">
                  {lebih ? `melebihi pagu ${formatRp(rincian - ask.pagu)}` : `sisa ${formatRp(ask.pagu - rincian)}`}
                </div>
              {/if}
            </div>

            <div style="display:flex; gap:6px;">
              <a href="/anggaran/sub/{ask.id}" class="btn btn-primary" style="font-size:11px;">Rincian →</a>
              <button onclick={() => hapus(ask)} class="btn btn-ghost" style="font-size:11px; color:var(--text-3);" title="Hapus sub kegiatan">✕</button>
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
{/if}

<Modal open={showSalin} judul="Salin dari tahun lain" lebar={680} onclose={() => showSalin = false}>
  {#if hasilSalin}
    <div style="font-size:13px; line-height:1.7;">
      <div style="font-size:15px; font-weight:700; margin-bottom:8px;">✓ Selesai disalin</div>
      <div>{hasilSalin.sub_disalin} sub kegiatan · {hasilSalin.item_disalin} item disalin ke tahun {tahunAktif?.tahun}.</div>
      {#if hasilSalin.item_harga_berubah > 0}
        <div>{hasilSalin.item_harga_berubah} item harganya disesuaikan dengan SHS tahun ini.</div>
      {/if}
      {#if hasilSalin.item_tanpa_shs > 0}
        <div style="color:#b45309;">⚠ {hasilSalin.item_tanpa_shs} item tidak menemukan padanan di SHS tahun ini — harganya tetap, periksa ulang.</div>
      {/if}
      {#if hasilSalin.sub_dilewati.length > 0}
        <div style="color:var(--text-3);">Dilewati karena sudah berisi: {hasilSalin.sub_dilewati.join(", ")}</div>
      {/if}
      <div style="color:var(--text-3); margin-top:6px;">Kondisi setelah salin tercatat di Riwayat Rekam.</div>
    </div>
    <div style="display:flex; justify-content:flex-end; margin-top:16px;">
      <button onclick={() => showSalin = false} class="btn btn-primary">Tutup</button>
    </div>
  {:else if grupSumber.length === 0 && memuatSalin}
    <p style="font-size:13px; color:var(--text-3);">Memuat sumber...</p>
  {:else}
    <label for="sumber-salin" class="label" style="display:block; margin-bottom:4px;">Ambil dari</label>
    <select id="sumber-salin" class="input" style="width:100%; margin-bottom:14px;" bind:value={kunciSumber} onchange={muatPratinjau}>
      {#each grupSumber as g}
        <optgroup label="Tahun {g.tahun}">
          {#each g.pilihan as p}
            <option value={p.kunci} disabled={!p.bisa}>{p.label}</option>
          {/each}
        </optgroup>
      {/each}
    </select>

    {#if pratinjau}
      {#if pratinjau.sub_kegiatan.length === 0}
        <p style="font-size:13px; color:var(--text-3);">Sumber ini tidak berisi sub kegiatan.</p>
      {:else}
        <div class="label" style="margin-bottom:6px;">Sub kegiatan yang disalin</div>
        <div class="daftar-salin">
          {#each pratinjau.sub_kegiatan as s (s.master_sub_kegiatan_id)}
            <label class="baris-salin" class:redup={s.sudah_berisi}>
              <input type="checkbox" checked={dipilih.has(s.master_sub_kegiatan_id)} disabled={s.sudah_berisi}
                onchange={() => toggleSub(s.master_sub_kegiatan_id)} />
              <div style="flex:1; min-width:0;">
                <div style="font-size:12px; font-weight:600;">{s.kode} — {s.uraian}</div>
                <div style="font-size:11px; color:var(--text-3);">
                  {s.jumlah_item} item · pagu {formatRp(s.pagu)}
                  {#if s.sudah_berisi}· <b>sudah berisi di tahun ini, dilewati</b>{:else if s.sudah_ada}· sudah ada (kosong), rincian akan diisi{/if}
                </div>
              </div>
              <div style="font-size:12px; font-weight:600; white-space:nowrap;">{formatRp(s.total_rincian)}</div>
            </label>
          {/each}
        </div>

        <div style="display:flex; flex-direction:column; gap:6px; margin:14px 0; font-size:12px;">
          <label style="display:flex; gap:8px; align-items:center; cursor:pointer;">
            <input type="checkbox" bind:checked={salinPagu} /> Salin juga pagu sub kegiatan
          </label>
          <label style="display:flex; gap:8px; align-items:center; cursor:pointer;">
            <input type="checkbox" bind:checked={sesuaikanHarga} /> Sesuaikan harga dengan SHS tahun {tahunAktif?.tahun} bila barangnya cocok
          </label>
          <div style="font-size:11px; color:var(--text-3);">Realisasi tidak ikut disalin. Data tahun sumber tidak berubah.</div>
        </div>

        <div style="display:flex; justify-content:space-between; align-items:center; gap:12px;">
          <div style="font-size:12px; color:var(--text-2);">{ringkasanPilih.sub} sub kegiatan · {ringkasanPilih.item} item · {formatRp(ringkasanPilih.total)}</div>
          <div style="display:flex; gap:8px;">
            <button onclick={() => showSalin = false} class="btn btn-ghost">Batal</button>
            <button onclick={jalankanSalin} disabled={submitting || dipilih.size === 0} class="btn btn-primary">
              {submitting ? "Menyalin..." : "Salin"}
            </button>
          </div>
        </div>
      {/if}
    {:else if memuatSalin}
      <p style="font-size:13px; color:var(--text-3);">Memuat pratinjau...</p>
    {/if}
  {/if}
</Modal>

<style>
  .kecil { font-size: 11px; color: var(--text-3); margin-bottom: 2px; }
  .angka-besar { font-size: 16px; font-weight: 700; font-variant-numeric: tabular-nums; }
  .bar { height: 6px; background: var(--surface-2); border-radius: 3px; overflow: hidden; }
  .isi { height: 100%; border-radius: 3px; transition: width .2s; }
  .tombol-pagu {
    background: none; border: none; padding: 0; cursor: pointer; font-family: inherit;
    font-size: 11px; color: var(--text-3);
  }
  .tombol-pagu:hover { color: var(--accent); text-decoration: underline; }
  .daftar-salin {
    max-height: 300px; overflow-y: auto;
    border: 1px solid var(--border); border-radius: 8px;
  }
  .baris-salin {
    display: flex; gap: 10px; align-items: center; padding: 8px 12px; cursor: pointer;
    border-top: 1px solid var(--border);
  }
  .baris-salin:first-child { border-top: none; }
  .baris-salin.redup { opacity: .55; cursor: default; }
</style>
