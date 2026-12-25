<script lang="ts">
  import { page } from "$app/stores";
  import LembarInputSipd from "$lib/components/LembarInputSipd.svelte";

  const tanya = $derived($page.url.searchParams);
</script>

<LembarInputSipd
  rencana={tanya.get("rencana") || "sekarang"}
  dasar={tanya.get("dasar") ?? ""}
  kembali={{ href: `/anggaran/bandingkan/sipd?${tanya}`, label: "Cocokkan dengan SIPD" }}
/>
