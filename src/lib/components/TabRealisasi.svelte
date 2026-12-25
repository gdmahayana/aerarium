<script lang="ts">
  import { page } from "$app/stores";

  /** Tiga halaman di bawah satu menu Realisasi */
  const TAB = [
    { href: "/anggaran/keuangan", label: "Keuangan" },
    { href: "/anggaran/fisik", label: "Fisik" },
    { href: "/anggaran/fisik?lihat=rekap", label: "Rekap dan laporan" },
  ];
  const rekap = $derived($page.url.searchParams.get("lihat") === "rekap" ? "?lihat=rekap" : "");
</script>

<nav aria-label="Realisasi">
  {#each TAB as t}
    {@const aktif = $page.url.pathname + rekap === t.href}
    <a href={t.href} class:aktif aria-current={aktif ? "page" : undefined}>{t.label}</a>
  {/each}
</nav>

<style>
  nav { display: flex; gap: 4px; margin-bottom: 20px; border-bottom: 1px solid var(--border); }
  a { padding: 8px 14px; margin-bottom: -1px; border-bottom: 2px solid transparent; font-size: 13px; font-weight: 600; color: var(--text-2); text-decoration: none; }
  a:hover { color: var(--text); }
  .aktif { color: var(--text); border-bottom-color: var(--accent); }
</style>
