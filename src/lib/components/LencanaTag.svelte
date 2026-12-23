<script lang="ts">
  import { JENIS_TAG, type JenisTag } from "$lib/tag";
  let { jenis }: { jenis: JenisTag } = $props();
</script>

<span title={JENIS_TAG[jenis].arti} style="background:{JENIS_TAG[jenis].warna};">{jenis}</span>

<style>
  span { font-size: 10px; font-weight: 700; padding: 2px 6px; border-radius: 3px; color: #fff; white-space: nowrap; }
</style>
