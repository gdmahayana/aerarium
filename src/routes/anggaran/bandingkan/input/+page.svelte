<script lang="ts">
  import { page } from "$app/stores";
  import LembarInputSipd from "$lib/components/LembarInputSipd.svelte";

  // Dibuka dari Bandingkan: A dianggap isi SIPD sekarang, B yang akan diketik
  const tanya = $derived($page.url.searchParams);
</script>

<LembarInputSipd
  rencana={tanya.get("b") || "sekarang"}
  dasar={tanya.get("a") ?? ""}
  kembali={{ href: `/anggaran/bandingkan?${tanya}`, label: "Bandingkan" }}
/>
