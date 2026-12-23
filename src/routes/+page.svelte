<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";
  // Aplikasi langsung membuka Anggaran. redirect() di load membuat SvelteKit gagal mulai di halaman pertama.
  onMount(() => goto("/anggaran", { replaceState: true }));
</script>
