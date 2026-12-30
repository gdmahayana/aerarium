<script lang="ts">
  // Versi ukuran kecil, sama dengan docs/logo/ikon-kecil.svg
  let { ukuran = 20 }: { ukuran?: number } = $props();
</script>

<svg width={ukuran} height={ukuran} viewBox="0 0 16 16" aria-hidden="true" style="display:block; flex-shrink:0;">
  <path fill="currentColor" d="M8 1 15 6V7H1V6Z"/>
  <path fill="currentColor" d="M7 8H9V13H12V15H4V13H7V12.500L3.800 10.600A1.600 1.600 0 0 1 3 9.200V8H5V9L7 10.200Z"/>
  <path fill="#e9a83a" d="M13 8V9.200A1.600 1.600 0 0 1 12.200 10.600L9 12.500V10.200L11 9V8Z"/>
</svg>
