<script lang="ts">
  import { JENIS_TAG, type Penetapan } from "$lib/tag";
  let { tag }: { tag: Penetapan } = $props();
</script>

<span title={JENIS_TAG[tag.jenis].arti} style="background:{JENIS_TAG[tag.jenis].warna};">{tag.nama}</span>

<style>
  span { font-size: 10px; font-weight: 700; padding: 2px 6px; border-radius: 3px; color: #fff; white-space: nowrap; }
</style>
