<script lang="ts">
  import "../app.css";
  import { toast } from "$lib/stores/toast";
  import Toast from "$lib/components/Toast.svelte";
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { afterNavigate, goto } from "$app/navigation";
  import BilahKerja from "$lib/components/BilahKerja.svelte";
  import { adaDpa, ujiCobaAktif, segarkanUjiCobaAktif } from "$lib/stores/ruang-kerja";
  import { cadanganOtomatis, cadanganTerakhir, jalankanCadanganOtomatis, segarkanCadangan, umurCadangan } from "$lib/stores/cadangan";
  import { invoke } from "@tauri-apps/api/core";

  let { children } = $props();

  let theme = $state<"dark"|"light">("dark");

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  let tahunList = $state<TahunAnggaran[]>([]);
  let tahunAktifId = $state<number | null>(null);
  let gantiTahun = $state(false);

  async function muatTahun() {
    try {
      tahunList = await invoke<TahunAnggaran[]>("get_tahun_anggaran");
      tahunAktifId = tahunList.find(t => t.aktif)?.id ?? null;
    } catch(e) { console.error(e); }
  }

  // Daftar tahun dimuat ulang tiap pindah halaman (mis. setelah tambah tahun)
  $effect(() => { $page.url.pathname; muatTahun(); });

  async function pilihTahun(e: Event) {
    const pilihan = e.target as HTMLSelectElement;
    if (pilihan.value === "kelola") {
      pilihan.value = String(tahunAktifId ?? "");
      return goto("/tahun-anggaran");
    }
    const id = Number(pilihan.value);
    if (!id || id === tahunAktifId) return;
    gantiTahun = true;
    try {
      await invoke("set_tahun_anggaran_aktif", { id });
      // Halaman memuat tahun aktif saat dibuka, jadi muat ulang penuh.
      // Rincian sub kegiatan milik tahun lama → kembali ke daftar sub kegiatan.
      const path = $page.url.pathname;
      const tujuan = path.startsWith("/anggaran/sub/") ? "/anggaran/sub" : path;
      window.location.assign(tujuan);
    } catch(err) {
      gantiTahun = false;
      toast.error(`Tahun tidak bisa diganti: ${err}`);
    }
  }

  onMount(() => {
    // Halaman Tahun Anggaran memberi tahu bila daftar/tahun aktif berubah
    const segarkan = () => muatTahun();
    window.addEventListener("tahun-berubah", segarkan);
    // Cadangan otomatis: saat dibuka, lalu tiap jam selama aplikasi tetap terbuka
    const cadangkan = () => jalankanCadanganOtomatis().catch(console.error);
    segarkanCadangan().catch(console.error);
    cadangkan();
    setInterval(cadangkan, 3_600_000);
    try { dilipat = JSON.parse(localStorage.getItem("aerarium-menu-dilipat") ?? "null") ?? dilipat; } catch { /* pakai bawaan */ }
    const saved = localStorage.getItem("aerarium-theme") || "dark";
    theme = saved as "dark"|"light";
    document.documentElement.setAttribute("data-theme", saved);
  });

  let isi = $state<HTMLElement | null>(null);
  afterNavigate(({ from, to }) => {
    // Saat aplikasi baru dibuka, from.url kosong.
    // Yang bergulir adalah <main>, bukan jendela, jadi SvelteKit tidak mengembalikannya ke atas
    if (from?.url && from.url.pathname !== to?.url?.pathname) isi?.scrollTo(0, 0);
    segarkanUjiCobaAktif().catch(console.error);
  });

  // Di tempat isi anggaran diubah, bilah kerja menunjukkan yang sedang diisi dan tombol Rekam
  let halamanIsi = $derived(/^\/anggaran\/sub(\/\d+)?$/.test($page.url.pathname));
  /** Dinaikkan supaya halaman yang terbuka dimuat ulang setelah isi ruang kerja berganti */
  let versiIsi = $state(0);

  // Halaman lain yang memakai isi ruang kerja cukup penanda saat isinya uji coba.
  // Halaman Anggaran menyebut uji cobanya sendiri di kartu Langkah berikutnya
  // Anggaran kas dan realisasi mengikuti DPA atau anggaran utama, jadi uji coba tidak memengaruhinya
  const TANPA_UJI_COBA = ["/anggaran/kas", "/anggaran/keuangan", "/anggaran/fisik"];
  let halamanAnggaran = $derived(!halamanIsi && !TANPA_UJI_COBA.includes($page.url.pathname) && ($page.url.pathname.startsWith("/anggaran/") || ["/alat/gaji", "/alat/prakiraan-maju"].includes($page.url.pathname)));

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("aerarium-theme", theme);
  }

  /** `juga` = halaman lain yang dibuka lewat tab di menu yang sama */
  const navGroups: { label: string; items: { href: string; label: string; ikon: string; juga?: string }[] }[] = [
    {
      label: "Penyusunan",
      items: [
        { href: "/anggaran", label: "Anggaran", ikon: "M4 20V10M10 20V4M16 20v-7M21 20H3" },
        { href: "/anggaran/sub", label: "Rincian Belanja", ikon: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" },
        { href: "/anggaran/uji-coba", label: "Rekam & Uji Coba", ikon: "M6 4v16M6 9c0 4 12 1 12-4M18 5h.01" },
        { href: "/anggaran/bandingkan", label: "Bandingkan", ikon: "M4 8h15l-4-4M20 16H5l4 4" },
        { href: "/anggaran/bandingkan/sipd", label: "Cocokkan SIPD", ikon: "M4 12l5 5L20 6" },
      ],
    },
    {
      label: "Pelaksanaan",
      items: [
        { href: "/anggaran/kas", label: "Anggaran Kas", ikon: "M4 5h16v15H4zM4 10h16M8 3v4M16 3v4M8 15h8" },
        { href: "/anggaran/keuangan", juga: "/anggaran/fisik", label: "Realisasi", ikon: "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4" },
      ],
    },
    {
      label: "Alat Bantu",
      items: [
        { href: "/alat/gaji", label: "Gaji & TPP", ikon: "M3 6h18v12H3zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6 9h.01M18 15h.01" },
        { href: "/alat/prakiraan-maju", label: "Prakiraan Maju", ikon: "M4 17l6-6 4 4 6-8M15 7h5v5" },
        { href: "/alat/usulan-shs", label: "Usulan SHS", ikon: "M6 3h9l4 4v14H6zM15 3v4h4M12.5 11v6M9.5 14h6" },
      ],
    },
    {
      label: "Data Referensi",
      items: [
        { href: "/kode", label: "Rujukan Kode", ikon: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM21 21l-5-5" },
        { href: "/ssh", label: "Database SHS", ikon: "M20 13l-7 7-9-9V4h7zM8 8h.01" },
        { href: "/master-data", label: "Master Data", ikon: "M4 6c0-4 16-4 16 0s-16 4-16 0v12c0 4 16 4 16 0V6M4 12c0 4 16 4 16 0" },
      ],
    },
  ];

  // Menu aktif = href terpanjang yang menjadi awalan path saat ini,
  // jadi /anggaran/sub/12 tetap menyorot "Rincian Belanja".
  let hrefAktif = $derived.by(() => {
    const path = $page.url.pathname;
    let terbaik = "";
    for (const g of navGroups) for (const it of g.items) {
      const cocok = path === it.href || path.startsWith(it.href + "/") || path === it.juga;
      if (cocok && it.href.length > terbaik.length) terbaik = it.href;
    }
    return terbaik;
  });

  // Kelompok yang dilipat hanya menampilkan menu yang sedang dibuka. Data referensi jarang dibuka,
  // jadi awalnya dilipat supaya semua menu muat di jendela tanpa digulir
  let dilipat = $state<string[]>(["Data Referensi"]);

  function lipat(label: string) {
    dilipat = dilipat.includes(label) ? dilipat.filter(l => l !== label) : [...dilipat, label];
    localStorage.setItem("aerarium-menu-dilipat", JSON.stringify(dilipat));
  }
</script>

<div style="display:flex; height:100vh; overflow:hidden;">
  <aside class="sidebar" style="width:220px; display:flex; flex-direction:column; flex-shrink:0;">
    <div style="padding:20px 16px 16px; border-bottom:1px solid var(--border);">
      <div class="sidebar-header">
        <div style="font-size:16px; font-weight:700; letter-spacing:-0.02em;">Aerarium</div>
        <div class="subtitle" style="font-size:11px; margin-top:2px; font-weight:500;">Ruang kerja anggaran</div>
      </div>
    </div>

    <div style="padding:12px 16px; border-bottom:1px solid var(--border);">
      <label for="pilih-tahun" class="sidebar-label" style="display:block; font-size:11px; font-weight:500; margin-bottom:6px;">Tahun anggaran aktif</label>
      {#if tahunList.length > 0}
        <select
          id="pilih-tahun"
          class="input sidebar-tahun"
          style="width:100%; font-size:13px; font-weight:600;"
          value={tahunAktifId ?? ""}
          onchange={pilihTahun}
          disabled={gantiTahun}
        >
          {#if tahunAktifId === null}<option value="">Pilih tahun...</option>{/if}
          {#each tahunList as t}
            <option value={t.id}>{t.tahun}</option>
          {/each}
          <option value="kelola">Kelola tahun...</option>
        </select>
      {:else}
        <a href="/tahun-anggaran" style="font-size:12px; color:var(--accent);">+ Buat tahun anggaran</a>
      {/if}
    </div>

    <nav style="flex:1; padding:8px 8px 12px; overflow-y:auto;">
      {#each navGroups as grup}
        {@const tutup = dilipat.includes(grup.label)}
        <button class="nav-grup" aria-expanded={!tutup} onclick={() => lipat(grup.label)}>{grup.label}<span aria-hidden="true">{tutup ? "▸" : "▾"}</span></button>
        {#each grup.items.filter(it => !tutup || it.href === hrefAktif) as item (item.href)}
          <a href={item.href} class="nav-item {hrefAktif === item.href ? 'active' : ''}" aria-current={hrefAktif === item.href ? "page" : undefined}>
            <svg class="nav-ikon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={item.ikon} /></svg>{item.label}
          </a>
        {/each}
      {/each}
    </nav>

    <a href="/cadangan" class="nav-item tautan-cadangan {$page.url.pathname === '/cadangan' ? 'active' : ''}" aria-current={$page.url.pathname === "/cadangan" ? "page" : undefined}>
      <span>Cadangan data</span>
      {#if $cadanganTerakhir !== undefined}
        {@const umur = umurCadangan($cadanganTerakhir)}
        {@const gagal = !!$cadanganOtomatis?.gagal}
        <span class="umur-cadangan" class:perlu={umur.perlu || gagal}>{gagal ? "gagal" : umur.teks}</span>
      {/if}
    </a>

    <div style="padding:12px 16px; border-top:1px solid var(--border); display:flex; align-items:center; justify-content:space-between;">
      <div style="font-size:11px; color:var(--text-3); font-weight:500;">v0.4.0-dev · AGPL-3.0</div>
      <button
        onclick={toggleTheme}
        style="background:none; border:1px solid var(--border); border-radius:6px; padding:4px 8px; cursor:pointer; font-size:12px; color:var(--text-3); font-family:inherit; display:flex; align-items:center; gap:4px;"
        title={theme === 'dark' ? 'Ganti ke tema terang' : 'Ganti ke tema gelap'}
        aria-label={theme === 'dark' ? 'Ganti ke tema terang' : 'Ganti ke tema gelap'}
      >{theme === 'dark' ? 'Terang' : 'Gelap'}</button>
    </div>
  </aside>

  <main bind:this={isi} style="flex:1; overflow:auto; padding:32px;">
    {#if $ujiCobaAktif && halamanAnggaran}
      <div class="penanda-uji-coba">
        <span>Uji coba: <strong>{$ujiCobaAktif.nama}</strong>. Anggaran utama tidak ikut berubah.</span>
        <span style="display:flex; gap:6px;">
          {#if $adaDpa && $page.url.pathname !== "/anggaran/pergeseran"}
            <a href="/anggaran/pergeseran" class="btn btn-ghost" style="font-size:11px; padding:4px 10px;">Cek pergeseran</a>
          {/if}
          {#if $page.url.pathname !== "/anggaran/uji-coba"}
            <a href="/anggaran/uji-coba" class="btn btn-ghost" style="font-size:11px; padding:4px 10px;">Rekam atau ganti</a>
          {/if}
        </span>
      </div>
    {/if}
    {#if halamanIsi}<BilahKerja onganti={() => versiIsi++} />{/if}
    {#key versiIsi}{@render children()}{/key}
  </main>
</div>
<Toast />
<ConfirmDialog />

<style>
  .tautan-cadangan { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin: 0 8px 8px; }
  .umur-cadangan { white-space: nowrap; font-size: 11px; font-weight: 500; color: var(--text-3); }
  /* Bilah samping gelap di kedua tema, jadi warnanya tidak ikut --warning tema terang */
  .umur-cadangan.perlu { color: #fbbf24; }
</style>
