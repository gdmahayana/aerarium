<script lang="ts">
  import type { Snippet } from "svelte";
  import TabHalaman from "./TabHalaman.svelte";

  let { aksi }: { aksi?: Snippet } = $props();

  const TAB = [
    { href: "/ssh", label: "Daftar harga" },
    { href: "/anggaran/petakan", label: "SHS rencana ke resmi" },
  ];
</script>

<TabHalaman judul="Database SHS" tab={TAB} {aksi} />
