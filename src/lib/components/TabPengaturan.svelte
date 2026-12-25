<script lang="ts">
  import type { Snippet } from "svelte";
  import TabHalaman from "./TabHalaman.svelte";

  let { aksi }: { aksi?: Snippet } = $props();

  const TAB = [
    { href: "/master-data", label: "Master data" },
    { href: "/tahun-anggaran", label: "Tahun anggaran" },
    { href: "/cadangan", label: "Cadangan data" },
  ];
</script>

<TabHalaman judul="Pengaturan" tab={TAB} {aksi} />
