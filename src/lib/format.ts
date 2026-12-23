const rupiah = new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", minimumFractionDigits: 0, maximumFractionDigits: 0 });

/** Nominal lengkap, tidak disingkat menjadi jt atau M. */
export function formatRp(n: number) {
  // Tanpa ini nol negatif, misalnya jumlah dari daftar kosong, tampil sebagai "-Rp 0"
  return rupiah.format(Math.round(n) || 0);
}

/** Waktu dari SQLite (UTC, "YYYY-MM-DD HH:MM:SS") dalam waktu setempat. */
export function formatWaktu(s: string) {
  return new Date(s.replace(" ", "T") + "Z").toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
}
