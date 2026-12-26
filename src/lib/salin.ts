import { toast } from "$lib/stores/toast";

/** Salin teks ke papan klip dan kabari hasilnya. */
export async function salin(teks: string, sebutan = teks) {
  try {
    await navigator.clipboard.writeText(teks);
    toast.success(`${sebutan} disalin`);
  } catch {
    toast.error("Tidak bisa disalin. Pilih teksnya lalu tekan Ctrl+C.");
  }
}
