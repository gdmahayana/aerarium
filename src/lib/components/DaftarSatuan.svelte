<script lang="ts">
  // Saran untuk isian satuan: pasang sekali per halaman, lalu beri input list="daftar-satuan".
  import { DAFTAR_SATUAN } from "$lib/satuan";
</script>

<datalist id="daftar-satuan">
  {#each DAFTAR_SATUAN as s}<option value={s}></option>{/each}
</datalist>
