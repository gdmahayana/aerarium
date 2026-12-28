<script lang="ts">
  import type { Snippet } from "svelte";
  import { page } from "$app/stores";

  interface Tab { href: string; label: string; }
  /** Beberapa halaman di bawah satu menu. `aksi` tampil di ujung kanan. */
  let { judul, tab, aksi }: { judul: string; tab: Tab[]; aksi?: Snippet } = $props();

  /** Tab yang alamat dan semua isi ?...-nya cocok; yang paling rinci menang */
  const cocok = $derived(tab
    .filter(t => {
      const [jalur, cari] = t.href.split("?");
      return $page.url.pathname === jalur && [...new URLSearchParams(cari)].every(([k, v]) => $page.url.searchParams.get(k) === v);
    })
    .toSorted((a, b) => b.href.length - a.href.length)[0]);
</script>

<div class="kepala">
  <h2>{judul}</h2>
  <nav aria-label={judul}>
    {#each tab as t (t.href)}
      <a href={t.href} class:aktif={t === cocok} aria-current={t === cocok ? "page" : undefined}>{t.label}</a>
    {/each}
  </nav>
  {#if aksi}<div class="aksi">{@render aksi()}</div>{/if}
</div>

<style>
  .kepala { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 24px; margin-bottom: 20px; border-bottom: 1px solid var(--border); }
  h2 { padding-bottom: 8px; font-size: 20px; }
  nav { display: flex; align-self: flex-end; gap: 4px; margin-bottom: -1px; }
  a { padding: 8px 12px 10px; border-bottom: 2px solid transparent; font-size: 13px; font-weight: 600; color: var(--text-2); }
  a:hover { color: var(--text); }
  .aktif { color: var(--text); border-bottom-color: var(--accent); }
  .aksi { display: flex; align-items: center; gap: 8px; margin-left: auto; padding-bottom: 8px; }
</style>
