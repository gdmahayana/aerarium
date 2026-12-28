export type SaringanSub = "semua" | "sisa" | "lebih" | "shs";

/** Pencarian di daftar sub kegiatan, tetap ada saat kembali dari halaman rincian. */
export const daftarSub = $state<{ cari: string; saring: SaringanSub; terakhir: number | null; saringan: { label: string; kode: string[] } | null }>({
  cari: "", saring: "semua", terakhir: null, saringan: null,
});
