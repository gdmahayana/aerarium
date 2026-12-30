<script lang="ts">
  import Lambang from "$lib/components/Lambang.svelte";
  import "../app.css";
  import { toast } from "$lib/stores/toast";
  import Toast from "$lib/components/Toast.svelte";
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { afterNavigate, goto } from "$app/navigation";
  import BilahKerja from "$lib/components/BilahKerja.svelte";
  import { segarkanUjiCobaAktif } from "$lib/stores/ruang-kerja";
  import { cadanganOtomatis, cadanganTerakhir, jalankanCadanganOtomatis, segarkanCadangan, umurCadangan } from "$lib/stores/cadangan";
  import { segarkanJalur } from "$lib/stores/jalur";
  import { mulaiProfil } from "$lib/stores/profil";
  import ProfilOpd from "$lib/components/ProfilOpd.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getVersion } from "@tauri-apps/api/app";

  let { children } = $props();

  let theme = $state<"dark"|"light">("dark");

  interface TahunAnggaran { id: number; tahun: number; aktif: boolean; }
  let tahunList = $state<TahunAnggaran[]>([]);
  let tahunAktifId = $state<number | null>(null);
  let gantiTahun = $state(false);
  let versi = $state("");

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
    const segarkan = () => { muatTahun(); segarkanJalur().catch(console.error); };
    window.addEventListener("tahun-berubah", segarkan);
    // Cadangan otomatis: saat dibuka, lalu tiap jam selama aplikasi tetap terbuka
    const cadangkan = () => jalankanCadanganOtomatis().catch(console.error);
    segarkanCadangan().catch(console.error);
    segarkanJalur().catch(console.error);
    mulaiProfil().catch(console.error);
    getVersion().then(v => versi = `v${v} · `).catch(console.error);
    cadangkan();
    setInterval(cadangkan, 3_600_000);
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
    // Program dan kegiatan hanya berubah lewat Master Data atau pemulihan cadangan
    if (from?.url && ["/master-data", "/cadangan"].includes(from.url.pathname)) segarkanJalur().catch(console.error);
  });

  /** Dinaikkan supaya halaman yang terbuka dimuat ulang setelah isi ruang kerja berganti */
  let versiIsi = $state(0);

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("aerarium-theme", theme);
  }

  /** `juga` = halaman lain yang dibuka lewat tab di menu yang sama */
  interface Menu { href: string; label: string; ikon: string; juga?: string[] }
  // Urutannya mengikuti pekerjaan setahun: menyusun, memeriksa dan memasukkan ke SIPD, lalu melaksanakan
  const navGroups: { label: string; items: Menu[] }[] = [
    {
      label: "",
      items: [
        { href: "/anggaran", label: "Anggaran", ikon: "M4 20V10M10 20V4M16 20v-7M21 20H3" },
      ],
    },
    {
      label: "Susun",
      items: [
        { href: "/anggaran/sub", label: "Rincian Belanja", ikon: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" },
        { href: "/alat/gaji", label: "Gaji & TPP", ikon: "M3 6h18v12H3zM12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6 9h.01M18 15h.01" },
        { href: "/alat/usulan-shs", label: "Usulan SHS", ikon: "M6 3h9l4 4v14H6zM12 11v6M9 14h6" },
        { href: "/alat/prakiraan-maju", label: "Prakiraan Maju", ikon: "M4 17l6-6 4 4 6-8M15 7h5v5" },
      ],
    },
    {
      label: "Periksa",
      items: [
        { href: "/anggaran/uji-coba", label: "Rekam & Uji Coba", ikon: "M6 4v16M6 9c0 4 12 1 12-4M18 5h.01" },
        { href: "/anggaran/bandingkan", label: "Bandingkan", ikon: "M4 8h15l-4-4M20 16H5l4 4" },
        { href: "/anggaran/bandingkan/sipd", label: "Cocokkan SIPD", ikon: "M4 12l5 5L20 6" },
      ],
    },
    {
      label: "Laksanakan",
      items: [
        { href: "/anggaran/kas", label: "Anggaran Kas", ikon: "M4 5h16v15H4zM4 10h16M8 3v4M16 3v4M8 15h8" },
        { href: "/anggaran/keuangan", juga: ["/anggaran/fisik"], label: "Realisasi", ikon: "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4" },
      ],
    },
    {
      label: "Rujukan",
      items: [
        { href: "/ssh", juga: ["/anggaran/petakan"], label: "Database SHS", ikon: "M20 13l-7 7-9-9V4h7zM8 8h.01" },
        { href: "/kode", label: "Rujukan Kode", ikon: "M9 4L7 20M17 4l-2 16M4 9h17M3 15h17" },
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
      if (it.juga?.includes(path)) return it.href;
      const cocok = path === it.href || path.startsWith(it.href + "/");
      if (cocok && it.href.length > terbaik.length) terbaik = it.href;
    }
    return terbaik;
  });
</script>

<div style="display:flex; height:100vh; overflow:hidden;">
  <aside class="sidebar" style="width:220px; display:flex; flex-direction:column; flex-shrink:0;">
    <div class="kepala-samping sidebar-header">
      <span class="merek"><Lambang /><strong>Aerarium</strong></span>
      {#if tahunList.length > 0}
        <select class="input sidebar-tahun" aria-label="Tahun anggaran aktif" title="Tahun anggaran aktif" value={tahunAktifId ?? ""} onchange={pilihTahun} disabled={gantiTahun}>
          {#if tahunAktifId === null}<option value="">Pilih tahun...</option>{/if}
          {#each tahunList as t}
            <option value={t.id}>{t.tahun}</option>
          {/each}
          <option value="kelola">Kelola tahun...</option>
        </select>
      {:else}
        <a href="/tahun-anggaran" style="font-size:12px; color:var(--accent);">+ Buat tahun</a>
      {/if}
    </div>
    <BilahKerja onganti={() => versiIsi++} />

    <nav style="flex:1; padding:8px 8px 6px; overflow-y:auto;">
      {#each navGroups as grup}
        {#if grup.label}<div class="nav-grup">{grup.label}</div>{/if}
        {#each grup.items as item (item.href)}
          <a href={item.href} class="nav-item {hrefAktif === item.href ? 'active' : ''}" aria-current={hrefAktif === item.href ? "page" : undefined}>
            <svg class="nav-ikon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={item.ikon} /></svg>{item.label}
          </a>
        {/each}
      {/each}
    </nav>

    <div class="kaki-samping">
      {#if $cadanganTerakhir !== undefined}
        {@const umur = umurCadangan($cadanganTerakhir)}
        {@const gagal = !!$cadanganOtomatis?.gagal}
        <a href="/cadangan" class="umur-cadangan" aria-current={$page.url.pathname === "/cadangan" ? "page" : undefined} class:perlu={umur.perlu || gagal}>Cadangan data: {gagal ? "gagal" : umur.teks}</a>
      {/if}
      <div class="versi">
        <span>{versi}AGPL</span>
        <button onclick={toggleTheme} title={theme === 'dark' ? 'Ganti ke tema terang' : 'Ganti ke tema gelap'}>{theme === 'dark' ? 'Terang' : 'Gelap'}</button>
      </div>
    </div>
  </aside>

  <main bind:this={isi} style="flex:1; overflow:auto; padding:24px 32px 32px;">
    {#key versiIsi}{@render children()}{/key}
  </main>
</div>
<Toast />
<ConfirmDialog />
<ProfilOpd onsimpan={() => { versiIsi++; segarkanJalur().catch(console.error); }} />

<style>
  .kepala-samping { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 16px 12px 12px 14px; }
  .merek { display: flex; align-items: center; gap: 7px; }
  .kepala-samping strong { font-size: 16px; letter-spacing: -0.02em; }
  .kepala-samping select { width: 80px; flex-shrink: 0; padding: 4px 24px 4px 10px; font-size: 13px; font-weight: 600; }
  .kaki-samping { padding: 8px; border-top: 1px solid var(--border); font-size: 12px; color: var(--text-3); }
  .umur-cadangan { display: block; padding: 4px 12px 6px; white-space: nowrap; color: var(--text-3); }
  .umur-cadangan[aria-current] { font-weight: 600; }
  .umur-cadangan:hover { text-decoration: underline; }
  /* Bilah samping gelap di kedua tema, jadi warnanya tidak ikut --warning tema terang */
  .umur-cadangan.perlu { color: #fbbf24; }
  .versi { display: flex; white-space: nowrap; align-items: center; justify-content: space-between; padding: 4px 8px 4px 12px; }
  .versi button { padding: 2px 8px; border: 1px solid var(--border); border-radius: 6px; background: none; color: inherit; font: inherit; cursor: pointer; }
</style>
