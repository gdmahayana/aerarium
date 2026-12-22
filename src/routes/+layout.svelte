<script lang="ts">
  import "../app.css";
  import Toast from "$lib/components/Toast.svelte";
  import ConfirmDialog from "$lib/components/ConfirmDialog.svelte";
  import { page } from "$app/stores";
  import { onMount } from "svelte";
  import { afterNavigate } from "$app/navigation";
  import { ujiCobaAktif, segarkanUjiCobaAktif } from "$lib/stores/ruang-kerja";

  let { children } = $props();

  let theme = $state<"dark"|"light">("dark");

  onMount(() => {
    const saved = localStorage.getItem("aerarium-theme") || "dark";
    theme = saved as "dark"|"light";
    document.documentElement.setAttribute("data-theme", saved);
  });

  afterNavigate(() => { segarkanUjiCobaAktif().catch(console.error); });

  // Halaman yang menampilkan isi ruang kerja, jadi perlu penanda saat isinya uji coba
  let halamanAnggaran = $derived($page.url.pathname === "/" || $page.url.pathname.startsWith("/anggaran"));

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("aerarium-theme", theme);
  }

  const navGroups = [
    {
      label: null,
      items: [
        { href: "/", label: "Dashboard" },
        { href: "/tahun-anggaran", label: "Tahun Anggaran" },
        { href: "/anggaran", label: "Anggaran" },
        { href: "/anggaran/uji-coba", label: "Rekam & Uji Coba" },
        { href: "/ssh", label: "Database SHS" },
        { href: "/kode-barang", label: "Kode Barang BMD" },
        { href: "/master-data", label: "Master Data" },
      ]
    },
  ];
</script>

<div style="display:flex; height:100vh; overflow:hidden;">
  <aside class="sidebar" style="width:220px; display:flex; flex-direction:column; flex-shrink:0;">
    <div style="padding:20px 16px 16px; border-bottom:1px solid var(--border);">
      <div class="sidebar-header">
        <div style="font-size:16px; font-weight:700; letter-spacing:-0.02em;">Aerarium</div>
        <div class="subtitle" style="font-size:11px; margin-top:2px; font-weight:500;">Budget Workspace</div>
      </div>
    </div>

    <nav style="flex:1; padding:12px 8px; overflow-y:auto;">
      {#each navGroups[0].items as item}
        <a
          href={item.href}
          class="nav-item {$page.url.pathname === item.href ? 'active' : ''}"
        >
          {item.label}
        </a>
      {/each}
    </nav>

    <div style="padding:12px 16px; border-top:1px solid var(--border); display:flex; align-items:center; justify-content:space-between;">
      <div style="font-size:11px; color:var(--text-3); font-weight:500;">v0.4.0-dev · AGPL-3.0</div>
      <button
        onclick={toggleTheme}
        style="background:none; border:1px solid var(--border); border-radius:6px; padding:4px 8px; cursor:pointer; font-size:12px; color:var(--text-3); font-family:inherit; display:flex; align-items:center; gap:4px;"
        title="Toggle tema"
      >{theme === 'dark' ? '☀' : '🌙'}</button>
    </div>
  </aside>

  <main style="flex:1; overflow:auto; padding:32px;">
    {#if $ujiCobaAktif && halamanAnggaran}
      <div class="penanda-uji-coba">
        <span>Uji coba: <strong>{$ujiCobaAktif.nama}</strong>. Anggaran utama tidak ikut berubah.</span>
        {#if $page.url.pathname !== "/anggaran/uji-coba"}
          <a href="/anggaran/uji-coba" class="btn btn-ghost" style="font-size:11px; padding:4px 10px;">Rekam atau ganti</a>
        {/if}
      </div>
    {/if}
    {@render children()}
  </main>
</div>
<Toast />
<ConfirmDialog />
