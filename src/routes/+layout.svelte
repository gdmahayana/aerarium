<script lang="ts">
  import "../app.css";
  import { toast } from "$lib/stores/toast";
  import Toast from "$lib/components/Toast.svelte";
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { afterNavigate } from "$app/navigation";
  import { adaDpa, ujiCobaAktif, segarkanUjiCobaAktif } from "$lib/stores/ruang-kerja";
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
    const id = Number((e.target as HTMLSelectElement).value);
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

  // Halaman yang menampilkan isi ruang kerja, jadi perlu penanda saat isinya uji coba
  // Halaman Anggaran menyebut uji cobanya sendiri di kartu Langkah berikutnya
  let halamanAnggaran = $derived($page.url.pathname === "/" || $page.url.pathname.startsWith("/anggaran/"));

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("aerarium-theme", theme);
  }

  const navGroups: { label: string | null; items: { href: string; label: string; ikon: string }[] }[] = [
    {
      label: null,
      items: [
        { href: "/", label: "Beranda", ikon: "M3 11l9-8 9 8M5 10v10h14V10" },
      ],
    },
    {
      label: "Penyusunan",
      items: [
        { href: "/anggaran", label: "Anggaran", ikon: "M4 20V10M10 20V4M16 20v-7M21 20H3" },
        { href: "/anggaran/sub", label: "Rincian Belanja", ikon: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" },
        { href: "/anggaran/uji-coba", label: "Rekam & Uji Coba", ikon: "M6 4v16M6 9c0 4 12 1 12-4M18 5h.01" },
        { href: "/anggaran/bandingkan", label: "Bandingkan", ikon: "M4 8h15l-4-4M20 16H5l4 4" },
      ],
    },
    {
      label: "Data Referensi",
      items: [
        { href: "/kode", label: "Rujukan Kode", ikon: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM21 21l-5-5" },
        { href: "/ssh", label: "Database SHS", ikon: "M20 13l-7 7-9-9V4h7zM8 8h.01" },
        { href: "/kode-barang", label: "Kode Barang", ikon: "M12 3l9 5v8l-9 5-9-5V8zM3 8l9 5 9-5M12 13v8" },
        { href: "/master-data", label: "Master Data", ikon: "M4 6c0-4 16-4 16 0s-16 4-16 0v12c0 4 16 4 16 0V6M4 12c0 4 16 4 16 0" },
        { href: "/tahun-anggaran", label: "Tahun Anggaran", ikon: "M4 5h16v16H4zM4 10h16M8 3v4M16 3v4" },
      ],
    },
  ];

  // Menu aktif = href terpanjang yang menjadi awalan path saat ini,
  // jadi /anggaran/sub/12 tetap menyorot "Rincian Belanja".
  let hrefAktif = $derived.by(() => {
    const path = $page.url.pathname;
    let terbaik = "";
    for (const g of navGroups) for (const it of g.items) {
      const cocok = it.href === "/" ? path === "/" : path === it.href || path.startsWith(it.href + "/");
      if (cocok && it.href.length > terbaik.length) terbaik = it.href;
    }
    return terbaik;
  });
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
        </select>
      {:else}
        <a href="/tahun-anggaran" style="font-size:12px; color:var(--accent);">+ Buat tahun anggaran</a>
      {/if}
    </div>

    <nav style="flex:1; padding:8px 8px 12px; overflow-y:auto;">
      {#each navGroups as grup}
        {#if grup.label}
          <div class="nav-grup">{grup.label}</div>
        {/if}
        {#each grup.items as item}
          <a href={item.href} class="nav-item {hrefAktif === item.href ? 'active' : ''}" aria-current={hrefAktif === item.href ? "page" : undefined}>
            <svg class="nav-ikon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={item.ikon} /></svg>{item.label}
          </a>
        {/each}
      {/each}
    </nav>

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
    {@render children()}
  </main>
</div>
<Toast />
<ConfirmDialog />
