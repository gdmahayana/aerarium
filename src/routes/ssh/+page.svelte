<script lang="ts">
  import { page } from "$app/stores";
  import DaftarSatuan from "$lib/components/DaftarSatuan.svelte";
  import Modal from "$lib/components/Modal.svelte";
  import NamaRekening from "$lib/components/NamaRekening.svelte";
  import { muatKamus } from "$lib/rekening";
  import SelisihShs from "$lib/components/SelisihShs.svelte";
  import { tanya } from "$lib/stores/confirm";
  import InputRupiah from "$lib/components/InputRupiah.svelte";
  import { formatRp } from "$lib/format";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "$lib/stores/toast";
  import { onDestroy, onMount } from "svelte";

  interface Shs {
    id: number;
    jenis: string;
    sumber: string;
    kode: string;
    kode_kelompok: string | null;
    uraian_kelompok: string | null;
    id_sipd: string | null;
    uraian: string;
    spesifikasi: string | null;
    satuan: string;
    harga: number;
    kode_rekening: string | null;
  }

  interface Ringkasan {
    jumlah: { sumber: string; jenis: string; jumlah: number }[];
    /** Hasil impor lama yang kolomnya bergeser: uraian berisi kode dan harganya 0 */
    jenis_bergeser: string[];
  }

  interface TahunAnggaran {
    id: number;
    tahun: number;
    aktif: boolean;
  }

  let tahunAktif = $state<TahunAnggaran | null>(null);
  let hasil = $state<{ baris: Shs[]; total: number }>({ baris: [], total: 0 });
  let ringkasan = $state<Ringkasan>({ jumlah: [], jenis_bergeser: [] });
  let permintaan = 0;
  let tunda: ReturnType<typeof setTimeout> | undefined;
  let anggaranId = $state<number | null>(null);
  let selisihShs = $state<SelisihShs>();
  let tabAktif = $state<'rencana'|'resmi'>('rencana');
  let cari = $state("");
  let filterJenis = $state("");
  let loading = $state(true);
  let importing = $state(false);
  let showModalImport = $state(false);
  let importJenis = $state("SSH");
  let halaman = $state(1);
  const perHalaman = 100;
  let showForm = $state(false);
  let submitting = $state(false);

  let form = $state({
    jenis: "SSH",
    kode: "",
    uraian: "",
    spesifikasi: "",
    satuan: "",
    harga: "",
    kode_rekening: "",
  });

  const jenisList = ["SSH", "SBU", "HSPK", "ASB"];

  onMount(async () => {
    try {
      await muatKamus();
      const list = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktif = list.find(t => t.aktif) || null;
      if (tahunAktif) {
        anggaranId = (await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: tahunAktif.id })).id;
        ringkasan = await invoke<Ringkasan>("get_ringkasan_shs", { tahunAnggaranId: tahunAktif.id });
        if (totalResmi > 0 && $page.url.searchParams.get("sumber") !== "rencana") tabAktif = "resmi";
        await muatHalaman();
      }
    } catch(e) { toast.error(String(e)); }
    finally { loading = false; }
  });

  onDestroy(() => clearTimeout(tunda));

  function pisahKode(kode: string | null) {
    return (kode ?? "").split(",").map(k => k.trim()).filter(Boolean);
  }

  /** Muat halaman yang sedang dibuka. Jawaban yang sudah kedaluwarsa diabaikan. */
  async function muatHalaman() {
    if (!tahunAktif) return;
    const ini = ++permintaan;
    const h = await invoke<{ baris: Shs[]; total: number }>("get_halaman_shs", {
      tahunAnggaranId: tahunAktif.id, sumber: tabAktif, jenis: filterJenis, cari, halaman, perHalaman,
    });
    if (ini !== permintaan) return;
    if (!h.baris.length && h.total > 0) {
      // Baris terakhir di halaman ini baru saja dihapus
      halaman = Math.ceil(h.total / perHalaman);
      return muatHalaman();
    }
    hasil = h;
  }

  /** Muat ulang jumlah dan isi setelah data SHS berubah. */
  async function segarkan() {
    if (!tahunAktif) return;
    ringkasan = await invoke<Ringkasan>("get_ringkasan_shs", { tahunAnggaranId: tahunAktif.id });
    await muatHalaman();
  }

  const tampilkan = () => muatHalaman().catch(e => toast.error(String(e)));

  function saring() {
    clearTimeout(tunda);
    halaman = 1;
    tampilkan();
  }

  function saatMengetik() {
    clearTimeout(tunda);
    tunda = setTimeout(saring, 200);
  }

  function bukaTab(tab: "rencana" | "resmi") {
    tabAktif = tab;
    showForm = false;
    saring();
  }

  async function ke(n: number) {
    halaman = n;
    await tampilkan();
    document.querySelector("main")?.scrollTo(0, 0);
  }

  const jumlah = (sumber: string) =>
    ringkasan.jumlah.filter(j => j.sumber === sumber).reduce((n, j) => n + j.jumlah, 0);
  let totalHalaman = $derived(Math.ceil(hasil.total / perHalaman));
  let totalRencana = $derived(jumlah("rencana"));
  let totalResmi = $derived(jumlah("resmi"));
  let jenisTersedia = $derived(ringkasan.jumlah.filter(j => j.sumber === tabAktif));

  const warnaBadgeJenis: Record<string, string> = {
    SSH:  "background:#1d4ed8; color:#fff;",
    SBU:  "background:#065f46; color:#fff;",
    HSPK: "background:#92400e; color:#fff;",
    ASB:  "background:#6b21a8; color:#fff;",
  };

  async function tambah() {
    if (!form.kode || !form.uraian || !form.satuan || !form.harga || !tahunAktif) return;
    submitting = true;
    try {
      await invoke("tambah_shs", {
        tahunAnggaranId: tahunAktif.id,
        jenis: form.jenis,
        sumber: tabAktif,
        kode: form.kode,
        uraian: form.uraian,
        spesifikasi: form.spesifikasi || null,
        satuan: form.satuan,
        harga: parseFloat(form.harga),
        kodeRekening: form.kode_rekening || null,
      });
      await segarkan();
      form = { jenis: "SSH", kode: "", uraian: "", spesifikasi: "", satuan: "", harga: "", kode_rekening: "" };
      showForm = false;
      await selisihShs?.muat();
    } catch(e) { toast.error(String(e)); }
    finally { submitting = false; }
  }

  async function hapus(id: number, uraian: string) {
    if (!(await tanya(`Hapus SHS "${uraian}"? Item rincian yang memakainya tetap ada, tetapi tidak lagi terhubung ke SHS ini.`))) return;
    try {
      await invoke("hapus_shs", { ids: [id] });
      await selisihShs?.muat();
      await segarkan();
    } catch(e) { toast.error(String(e)); }
  }

  async function exportSHSRencana() {
    if (!tahunAktif) return;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const filePath = await save({
        filters: [{ name: "Excel", extensions: ["xlsx"] }],
        defaultPath: "SHS_Rencana_" + tahunAktif.tahun + ".xlsx",
      });
      if (!filePath) return;
      const count = await invoke<number>("export_shs_rencana", {
        tahunAnggaranId: tahunAktif.id,
        outputPath: filePath,
      });
      toast.success(`${count} SHS rencana tersimpan ke Excel`);
    } catch(e) { toast.error(String(e)); }
  }

  async function exportSHSResmi() {
    if (!tahunAktif) return;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const filePath = await save({
        filters: [{ name: "Excel", extensions: ["xlsx"] }],
        defaultPath: "SHS_Resmi_" + tahunAktif.tahun + ".xlsx",
      });
      if (!filePath) return;
      const count = await invoke<number>("export_shs_resmi", {
        tahunAnggaranId: tahunAktif.id,
        outputPath: filePath,
      });
      toast.success(`${count} SHS resmi tersimpan ke Excel`);
    } catch(e) { toast.error(String(e)); }
  }

  async function importExcel() {
    if (!tahunAktif) return;
    importing = true;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const filePath = await open({
        filters: [{ name: "Excel", extensions: ["xlsx", "xls"] }],
      });
      if (!filePath) return;
      const result = await invoke<{inserted:number, updated:number, skipped:number, kode_barang_inserted:number, rekening_inserted:number, item_tertaut:number, rusak_dibersihkan:number, tidak_di_file:number[], tahun_file:number|null, usulan:{disetujui:number, harga_berbeda:number, menunggu:number}}>("import_shs", {
        filePath: filePath as string,
        tahunAnggaranId: tahunAktif.id,
        jenis: importJenis,
      });
      await muatKamus();
      await segarkan();
      showModalImport = false;
      await selisihShs?.muat();
      toast.success(
        importJenis + " Resmi selesai! " +
        result.inserted + " baru · " + result.updated + " diperbarui · " + result.skipped + " dilewati | " +
        result.kode_barang_inserted + " kode barang · " + result.rekening_inserted + " relasi rekening | " +
        result.item_tertaut + " item rincian baru terhubung ke SHS" +
        (result.rusak_dibersihkan > 0 ? " | " + result.rusak_dibersihkan + " baris salah dari impor lama diganti" : ""),
        8000
      );
      const u = result.usulan;
      if (u.disetujui + u.harga_berbeda + u.menunggu > 0) toast.success(
        `Usulan SHS Anda: ${u.disetujui} disetujui, ${u.harga_berbeda} terbit dengan harga berbeda, ${u.menunggu} masih menunggu. Rinciannya di Usulan SHS.`, 12000,
      );
      if (result.tahun_file && result.tahun_file !== tahunAktif.tahun) {
        toast.warning(`File ini untuk tahun ${result.tahun_file}, tetapi masuk ke tahun ${tahunAktif.tahun}.`, 12000);
      }
      const lama = result.tidak_di_file;
      if (lama.length > 0 && await tanya(
        `${lama.length} ${importJenis} dari impor sebelumnya tidak ada di file ini. Hapus supaya harga hanya dibandingkan dengan file yang baru? Item rincian dan harganya tidak berubah.`,
        { title: `${importJenis} lama` }
      )) {
        await invoke("hapus_shs", { ids: lama });
        await segarkan();
        await selisihShs?.muat();
        toast.success(`${lama.length} ${importJenis} lama dihapus`);
      }
    } catch(e) { toast.error(String(e), 12000); }
    finally { importing = false; }
  }
</script>

<DaftarSatuan />

<!-- Modal pilih jenis sebelum import -->
<Modal open={showModalImport} judul="Impor SHS Resmi" lebar={420} onclose={() => showModalImport = false}>
      <p style="font-size:12px; color:var(--text-3); margin:0 0 20px;">Pilih jenis SHS sesuai file Excel yang akan diimpor. Kolom dibaca dari judulnya, jadi format SIPD lama dan 2027 sama-sama bisa.</p>

      <div class="label" style="margin-bottom:10px;">Jenis SHS</div>
      <div style="display:flex; flex-direction:column; gap:8px; margin-bottom:20px;">
        {#each jenisList as j}
          <button
            onclick={() => importJenis = j}
            style="display:flex; align-items:center; gap:12px; padding:12px 16px; border-radius:8px; border:2px solid {importJenis === j ? 'var(--accent)' : 'var(--border)'}; background:{importJenis === j ? 'var(--surface-2)' : 'transparent'}; cursor:pointer; text-align:left;"
          >
            <span style="font-size:12px; font-weight:700; padding:2px 8px; border-radius:4px; {warnaBadgeJenis[j] || ''}">{j}</span>
            <span style="font-size:12px; color:var(--text-2);">
              {#if j === 'SSH'}Standar Harga Satuan
              {:else if j === 'SBU'}Standar Biaya Umum
              {:else if j === 'HSPK'}Harga Satuan Pekerjaan Konstruksi
              {:else if j === 'ASB'}Analisis Standar Belanja{/if}
            </span>
          </button>
        {/each}
      </div>

      <div style="display:flex; gap:10px;">
        <button onclick={importExcel} disabled={importing} class="btn btn-primary">
          {importing ? "Mengimpor..." : "Pilih file dan impor"}
        </button>
        <button onclick={() => showModalImport = false} class="btn btn-ghost">Batal</button>
      </div>
</Modal>

<div class="page-header">
  <h2>Database SHS</h2>
  <p>Standar Satuan Harga — referensi harga untuk penyusunan rincian belanja</p>
</div>


{#if loading}
  <p style="font-size:13px; color:var(--text-3);">Memuat...</p>
{:else if !tahunAktif}
  <div class="card" style="padding:48px; text-align:center; max-width:400px; margin:60px auto;">
    <p style="font-size:13px; color:var(--text-2); margin-bottom:16px;">Belum ada tahun anggaran aktif.</p>
    <a href="/tahun-anggaran" class="btn btn-primary">Atur Tahun Anggaran</a>
  </div>
{:else}
  {#if anggaranId}<SelisihShs bind:this={selisihShs} {anggaranId} />{/if}

  {#if ringkasan.jenis_bergeser.length > 0}
    <div class="card" style="padding:12px 16px; margin-bottom:16px; font-size:13px; border-color:var(--warning);">
      <strong>{ringkasan.jenis_bergeser.join(", ")} perlu diimpor ulang.</strong>
      Impor sebelumnya membaca kolomnya bergeser. Impor lagi file Excel yang sama, dan baris yang salah akan diganti.
    </div>
  {/if}

  <!-- Tab -->
  <div style="display:flex; gap:0; margin-bottom:20px; border-bottom:1px solid var(--border);">
    <button
      onclick={() => bukaTab('rencana')}
      style="padding:10px 20px; font-size:13px; font-weight:600; background:none; border:none; cursor:pointer; border-bottom:2px solid {tabAktif === 'rencana' ? 'var(--accent)' : 'transparent'}; color:{tabAktif === 'rencana' ? 'var(--accent)' : 'var(--text-3)'};"
    >SHS Rencana <span style="font-size:11px; margin-left:4px;">({totalRencana})</span></button>
    <button
      onclick={() => bukaTab('resmi')}
      style="padding:10px 20px; font-size:13px; font-weight:600; background:none; border:none; cursor:pointer; border-bottom:2px solid {tabAktif === 'resmi' ? 'var(--accent)' : 'transparent'}; color:{tabAktif === 'resmi' ? 'var(--accent)' : 'var(--text-3)'};"
    >SHS Resmi <span style="font-size:11px; margin-left:4px;">({totalResmi})</span></button>
  </div>

  <!-- Deskripsi tab -->
  <div style="font-size:12px; color:var(--text-3); margin-bottom:16px; padding:10px 14px; background:var(--surface-2); border-radius:6px;">
    {#if tabAktif === 'rencana'}
      <strong style="color:var(--text-2);">SHS Rencana</strong> — harga yang belum terbit di SHS resmi. Bisa dipakai di semua tahap, termasuk pergeseran DPA dan DPPA.
      Usulan yang sudah diajukan masuk ke sini dari <a href="/alat/usulan-shs" style="color:var(--accent);">Usulan SHS</a>, dan pindah ke SHS Resmi setelah terbit di impor SIPD. Perkiraan harga lain bisa ditambah manual.
    {:else}
      <strong style="color:var(--text-2);">SHS Resmi</strong> — harga yang telah ditetapkan BPKAD setelah survei.
      Input manual mengikuti dokumen resmi, atau impor dari file Excel SIPD.
    {/if}
  </div>

  <!-- Toolbar -->
  <div style="display:flex; align-items:center; gap:10px; margin-bottom:16px; flex-wrap:wrap;">
    <input type="text" aria-label="Cari SHS" placeholder="Cari kode, uraian, atau rekening..." bind:value={cari} oninput={saatMengetik} class="input" style="flex:1; min-width:200px; max-width:320px;" />
    <select class="input" style="width:120px;" bind:value={filterJenis} onchange={saring}>
      <option value="">Semua Jenis</option>
      {#each jenisTersedia as j}
        <option value={j.jenis}>{j.jenis} ({j.jumlah})</option>
      {/each}
    </select>
    <div style="flex:1;"></div>
    <button onclick={() => { showForm = !showForm; }} class="btn {tabAktif === 'resmi' ? 'btn-ghost' : 'btn-primary'}" style="font-size:12px;">
      + Tambah manual
    </button>
    {#if tabAktif === 'rencana' && totalRencana > 0}
      <button onclick={exportSHSRencana} class="btn btn-ghost" style="font-size:12px;">
        Ekspor Excel
      </button>
    {/if}
    {#if tabAktif === 'resmi'}
      {#if totalResmi > 0}
        <button onclick={exportSHSResmi} class="btn btn-ghost" style="font-size:12px;">
          Ekspor Excel
        </button>
      {/if}
      <button onclick={() => showModalImport = true} disabled={importing} class="btn btn-primary" style="font-size:12px;">
        Impor Excel
      </button>
    {/if}
  </div>

  <!-- Form input manual -->
  {#if showForm}
    <div class="card" style="padding:16px; margin-bottom:16px; border:1px solid var(--accent);">
      <div style="font-size:12px; font-weight:600; color:var(--text-2); margin-bottom:12px;">
        Tambah SHS {tabAktif === 'rencana' ? 'Rencana' : 'Resmi'} 
      </div>
      <div style="display:flex; gap:10px; flex-wrap:wrap; align-items:flex-end;">
        <div style="flex:0 0 100px;">
          <div class="label" style="margin-bottom:4px;">Jenis</div>
          <select class="input" bind:value={form.jenis}>
            {#each jenisList as j}
              <option value={j}>{j}</option>
            {/each}
          </select>
        </div>
        <div style="flex:0 0 160px;">
          <div class="label" style="margin-bottom:4px;">Kode</div>
          <input class="input" bind:value={form.kode} placeholder="Kode SHS..." />
        </div>
        <div style="flex:2; min-width:200px;">
          <div class="label" style="margin-bottom:4px;">Uraian / Nama Barang</div>
          <input class="input" bind:value={form.uraian} placeholder="Nama barang atau jasa..." autofocus />
        </div>
        <div style="flex:1; min-width:160px;">
          <div class="label" style="margin-bottom:4px;">Spesifikasi</div>
          <input class="input" bind:value={form.spesifikasi} placeholder="Spesifikasi teknis..." />
        </div>
        <div style="flex:0 0 120px;">
          <div class="label" style="margin-bottom:4px;">Satuan</div>
          <input class="input" list="daftar-satuan" bind:value={form.satuan} placeholder="Unit, Kg, Lembar..." />
        </div>
        <div style="flex:0 0 160px;">
          <div class="label" style="margin-bottom:4px;">Harga</div>
          <InputRupiah aria-label="Harga" bind:value={form.harga} placeholder="0" />
        </div>
        <div style="flex:1; min-width:200px;">
          <div class="label" style="margin-bottom:4px;">Kode Rekening <span style="color:var(--text-3); font-weight:400;">(pisah koma jika lebih dari satu)</span></div>
          <input class="input" bind:value={form.kode_rekening} placeholder="5.1.02.01.001.00001, 5.1.02.03.003.00001" />
          {#each pisahKode(form.kode_rekening) as rek}
            <div style="margin-top:4px;"><NamaRekening kode={rek} /></div>
          {/each}
        </div>
        <div style="display:flex; gap:8px;">
          <button onclick={tambah} disabled={submitting || !form.kode || !form.uraian || !form.satuan || !form.harga} class="btn btn-primary">
            {submitting ? "Menyimpan..." : "Simpan"}
          </button>
          <button onclick={() => showForm = false} class="btn btn-ghost">Batal</button>
        </div>
      </div>
    </div>
  {/if}

  <!-- List -->
  {#if hasil.baris.length === 0}
    <div class="card" style="padding:48px; text-align:center;">
      {#if jumlah(tabAktif) === 0}
        <p style="font-size:13px; color:var(--text-3); margin-bottom:16px;">
          Belum ada SHS {tabAktif === 'rencana' ? 'Rencana' : 'Resmi'}.
        </p>
        {#if tabAktif === 'rencana'}
          <p style="font-size:12px; color:var(--text-3);">Ajukan harga baru di Usulan SHS, atau tambah perkiraan harga secara manual.</p>
        {:else}
          <p style="font-size:12px; color:var(--text-3);">Input manual atau impor dari Excel setelah SHS resmi terbit.</p>
        {/if}
      {:else}
        <p style="font-size:13px; color:var(--text-3);">Tidak ada hasil untuk pencarian ini.</p>
      {/if}
    </div>
  {:else}
    <div style="font-size:12px; color:var(--text-3); margin-bottom:8px;">Menampilkan {(halaman-1)*perHalaman+1}–{Math.min(halaman*perHalaman, hasil.total)} dari {hasil.total.toLocaleString("id-ID")} item</div>
    <div class="card" style="overflow-x:auto;">
      <table style="width:100%; border-collapse:collapse;">
        <thead>
          <tr style="border-bottom:1px solid var(--border);">
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Jenis</th>
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Kode</th>
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Uraian</th>
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Spesifikasi</th>
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Satuan</th>
            <th style="padding:10px; text-align:left; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Rekening</th>
            <th style="padding:10px; text-align:right; font-size:11px; font-weight:600; color:var(--text-3); text-transform:uppercase;">Harga</th>
            <th style="padding:10px;"></th>
          </tr>
        </thead>
        <tbody>
          {#each hasil.baris as item, i}
            <tr style="border-bottom:1px solid var(--border); {i % 2 === 1 ? 'background:rgba(255,255,255,0.02);' : ''}">
              <td style="padding:10px;"><span style="font-size:11px; font-weight:600; padding:2px 8px; border-radius:4px; {warnaBadgeJenis[item.jenis] || 'background:var(--surface-2); color:var(--text-2);'} ">{item.jenis}</span></td>
              <td style="padding:10px; font-size:12px; color:var(--text-3); font-family:monospace;">{item.kode}</td>
              <td style="padding:10px; font-size:13px; color:var(--text);">{item.uraian}</td>
              <td style="padding:10px; font-size:12px; color:var(--text-3);">{item.spesifikasi || '—'}</td>
              <td style="padding:10px; font-size:12px; color:var(--text-2);">{item.satuan}</td>
              <td style="padding:8px 10px; font-size:11px; color:var(--text-3);">
                {#if item.kode_rekening}
                  <div style="display:flex; flex-direction:column; gap:3px;">
                    {#each pisahKode(item.kode_rekening) as rek}
                      <NamaRekening kode={rek} />
                    {/each}
                  </div>
                {:else}<span style="color:var(--text-3)">—</span>{/if}
              </td>
              <td style="padding:10px; font-size:13px; color:var(--text); text-align:right; white-space:nowrap; font-variant-numeric:tabular-nums;">{formatRp(item.harga)}</td>
              <td style="padding:10px;">
                <button onclick={() => hapus(item.id, item.uraian)} class="btn btn-ghost" style="font-size:11px; color:var(--text-3);">Hapus</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    {#if totalHalaman > 1}
      <div style="display:flex; align-items:center; justify-content:center; gap:8px; margin-top:16px;">
        <button
          class="btn btn-ghost" style="font-size:12px;"
          disabled={halaman === 1}
          onclick={() => ke(halaman - 1)}
        >Sebelumnya</button>

        {#each Array.from({length: totalHalaman}, (_, i) => i + 1).filter(p => p === 1 || p === totalHalaman || Math.abs(p - halaman) <= 2) as p, i}
          {#if i > 0 && p - (Array.from({length: totalHalaman}, (_, i) => i + 1).filter(p => p === 1 || p === totalHalaman || Math.abs(p - halaman) <= 2)[i-1]) > 1}
            <span style="color:var(--text-3);">...</span>
          {/if}
          <button
            class="btn {halaman === p ? 'btn-primary' : 'btn-ghost'}" style="font-size:12px; min-width:36px;"
            onclick={() => ke(p)}
          >{p}</button>
        {/each}

        <button
          class="btn btn-ghost" style="font-size:12px;"
          disabled={halaman === totalHalaman}
          onclick={() => ke(halaman + 1)}
        >Berikutnya</button>
      </div>
    {/if}
  {/if}
{/if}
