<script module lang="ts">
  import { invoke } from "@tauri-apps/api/core";

  let tersimpan: Promise<string[]> | null = null;
  /** Panggil setelah daftar satuan diimpor ulang. */
  export function lupakanSatuan() { tersimpan = null; }
</script>

<script lang="ts">
  // Saran untuk isian satuan: pasang sekali per halaman, lalu beri input list="daftar-satuan".
  // Satuan di luar daftar tetap boleh diketik, jadi gagal memuatnya tidak menghalangi apa pun.
  let daftar = $state.raw<string[]>([]);
  tersimpan ??= invoke<string[]>("get_daftar_satuan").catch(() => { tersimpan = null; return []; });
  tersimpan.then(d => daftar = d);
</script>

<datalist id="daftar-satuan">
  {#each daftar as s}<option value={s}></option>{/each}
</datalist>
