/**
 * Baca tempelan `kode<pemisah>uraian` per baris. Pemisah: tab, titik koma, atau koma.
 * Hanya pemisah pertama yang dipakai, jadi uraian boleh mengandung koma.
 * Baris yang bukan rekening (kepala tabel, nomenklatur program) masuk ke `dilewati`.
 */
export function bacaRekening(teks: string): { data: [string, string][]; dilewati: number } {
  const data: [string, string][] = [];
  let dilewati = 0;
  for (const baris of teks.split(/\r?\n/)) {
    if (!baris.trim()) continue;
    const cocok = baris.match(/^\s*"?(\d+(?:\.\d+)*)\.?"?\s*[\t;,]\s*(.+)$/);
    const uraian = cocok?.[2].trim().replace(/[\t;,]+$/, "").replace(/^"(.*)"$/, "$1").replaceAll('""', '"').trim();
    // Uraian rekening selalu diawali huruf; baris nomenklatur (2,13,01,...) tidak
    if (cocok && uraian && /^\p{L}/u.test(uraian)) data.push([cocok[1], uraian]);
    else dilewati++;
  }
  return { data, dilewati };
}
