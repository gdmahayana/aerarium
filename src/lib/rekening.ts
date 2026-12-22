import { invoke } from "@tauri-apps/api/core";
import { writable } from "svelte/store";

/** Nama rekening menurut kode tanpa nol di depan, mis. "5.1.2.1". */
export const kamusRekening = writable<Record<string, string>>({});

/** Ambil nama rekening terbaru. Panggil saat halaman dibuka. */
export async function muatKamus() {
  kamusRekening.set(await invoke<Record<string, string>>("get_nama_rekening"));
}

/** Nama kode ini dan nama induknya yang diketahui, dari akun ke bawah. */
export function cariNama(kode: string, kamus: Record<string, string>): { nama?: string; induk: string[] } {
  const bagian = kode.trim().split(".").map((b) => b.replace(/^0+/, ""));
  const nama = bagian.map((_, i) => kamus[bagian.slice(0, i + 1).join(".")]);
  return { nama: nama.at(-1), induk: nama.slice(0, -1).filter(Boolean) };
}

/** Satu tingkat kode rekening, dari akun sampai sub rincian objek. */
export interface Jenjang { kode: string; tingkat: string; uraian: string | null; }

/** Nama induk rekening berurutan, mis. "Belanja Daerah › Belanja Operasi › ...". */
export function barisInduk(induk: Jenjang[]): string {
  return induk.map((j) => j.uraian ?? j.kode).join(" › ");
}

/** Sama seperti `barisInduk`, dari kode dan daftar nama rekening. */
export function indukRekening(kode: string, nama: Map<string, string>): string {
  const bagian = kode.split(".");
  return bagian.slice(0, -1).map((_, i) => {
    const k = bagian.slice(0, i + 1).join(".");
    return nama.get(k) ?? k;
  }).join(" › ");
}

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
