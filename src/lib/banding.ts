/** Rencana anggaran kas dibanding realisasi LPJ, per bulan dan sejak Januari. */
import { tulisPersen } from "$lib/ancer";

export interface BarisBanding {
  kode: string; uraian: string;
  rencana: number[];
  /** null bila tidak bisa diketahui dari laporan yang ada */
  realisasi: (number | null)[];
  /** Realisasi sejak Januari sampai bulan itu */
  sampai: (number | null)[];
}
export interface SubBanding { kode: string; uraian: string; rekening: BarisBanding[]; }
export interface BandingKas { laporan: number[]; sub: SubBanding[]; }

/** Beda sampai sebesar ini dari rencananya masih dianggap sesuai */
export const TOLERANSI = 0.1;

export type Status = "sesuai" | "lebih" | "kurang";
export interface Hasil { rencana: number; realisasi: number | null; selisih: number; status: Status | null; }

export function nilai(rencana: number, realisasi: number | null): Hasil {
  if (realisasi === null) return { rencana, realisasi, selisih: 0, status: null };
  const selisih = realisasi - rencana;
  const meleset = Math.abs(selisih) >= 1 && Math.abs(selisih) > rencana * TOLERANSI;
  return { rencana, realisasi, selisih, status: !meleset ? "sesuai" : selisih > 0 ? "lebih" : "kurang" };
}

/** Bulan dihitung dari 0. Kumulatif berarti sejak Januari sampai bulan itu. */
export function banding(baris: BarisBanding[], bulan: number, kumulatif: boolean): Hasil {
  let rencana = 0;
  let realisasi: number | null = 0;
  for (const b of baris) {
    for (let i = kumulatif ? 0 : bulan; i <= bulan; i++) rencana += b.rencana[i];
    const n = (kumulatif ? b.sampai : b.realisasi)[bulan];
    realisasi = realisasi === null || n === null ? null : realisasi + n;
  }
  return nilai(rencana, realisasi);
}

export const meleset = (h: Hasil) => h.status === "lebih" || h.status === "kurang";

export function keterangan(h: Hasil): string {
  if (h.status === null) return "Belum ada laporan";
  if (h.status === "sesuai") return Math.abs(h.selisih) < 1 ? "Sesuai rencana" : "Hampir sesuai";
  if (!h.rencana) return "Tidak direncanakan";
  if (!h.realisasi) return "Belum terealisasi";
  // Persennya tidak lagi berarti bila rencananya sangat kecil
  if (h.selisih > h.rencana * 10) return "Jauh melebihi rencana";
  return `${h.status === "lebih" ? "Melebihi" : "Di bawah"} rencana ${tulisPersen(Math.abs(h.selisih), h.rencana)}`;
}
