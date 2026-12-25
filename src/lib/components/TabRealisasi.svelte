<script lang="ts">
  import type { Snippet } from "svelte";
  import TabHalaman from "./TabHalaman.svelte";

  let { aksi }: { aksi?: Snippet } = $props();

  const TAB = [
    { href: "/anggaran/keuangan", label: "Keuangan" },
    { href: "/anggaran/fisik", label: "Fisik" },
    { href: "/anggaran/fisik?lihat=rekap", label: "Rekap dan laporan" },
  ];
</script>

<TabHalaman judul="Realisasi" tab={TAB} {aksi} />
