/** Tulisan rupiah atau jumlah gaya Indonesia: titik pemisah ribuan, koma desimal. */
export function tulisAngka(n: number | string | null | undefined): string {
  if (n === "" || n === null || n === undefined || !Number.isFinite(Number(n))) return "";
  return new Intl.NumberFormat("id-ID", { maximumFractionDigits: 10 }).format(Number(n));
}

/** Rapikan yang sedang diketik tanpa membuang koma yang baru saja ditulis. */
export function rapikanKetikan(teks: string): string {
  const [bulat, ...pecahan] = teks.replace(/[^\d,]/g, "").split(",");
  const ribuan = bulat.replace(/^0+(?=\d)/, "").replace(/\B(?=(\d{3})+$)/g, ".");
  return pecahan.length ? `${ribuan || "0"},${pecahan.join("")}` : ribuan;
}

/** "12.500.000,5" menjadi "12500000.5". Kosong tetap kosong. */
export function bacaAngka(teks: string): string {
  return teks.replace(/[^\d,]/g, "").replace(",", ".").replace(/\.$/, "");
}

/**
 * Angka tempelan dari Excel atau SIPD. "Rp 1.250.000,00" dan "1,250,000.00" dibaca sama,
 * dan "1250000.50" dibaca sebagai desimal, bukan ribuan.
 */
export function bacaTempelan(teks: string): string {
  const t = teks.replace(/[^\d.,]/g, "").replace(/^[.,]+|[.,]+$/g, "");
  const titik = t.lastIndexOf("."), koma = t.lastIndexOf(",");
  const akhir = Math.max(titik, koma);
  if (akhir < 0) return t;
  const tanda = t[akhir];
  const jumlah = t.split(tanda).length - 1;
  const duaTanda = titik >= 0 && koma >= 0;
  // Satu tanda yang diikuti tepat tiga angka adalah pemisah ribuan
  const desimal = jumlah === 1 && (duaTanda || t.length - akhir - 1 !== 3);
  const angka = (s: string) => s.replace(/[.,]/g, "");
  return desimal ? `${angka(t.slice(0, akhir)) || "0"}.${angka(t.slice(akhir + 1))}` : angka(t);
}
