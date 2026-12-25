<script lang="ts">
  import type { Snippet } from "svelte";
  import TabHalaman from "./TabHalaman.svelte";

  let { aksi }: { aksi?: Snippet } = $props();

  const TAB = [
    { href: "/ssh", label: "Database SHS" },
    { href: "/alat/usulan-shs", label: "Usulan SHS" },
    { href: "/anggaran/petakan", label: "SHS rencana ke resmi" },
    { href: "/kode", label: "Rujukan kode" },
  ];
</script>

<TabHalaman judul="Harga & Kode" tab={TAB} {aksi} />
