/** Realisasi fisik: persentase tiap item menurut metodenya, tanpa digabung atau dibobot. */
import { bagianPeriode, daftarPeriode, type IsianGaji } from "$lib/gaji";
import type { Kredit } from "$lib/kredit";

export type Metode = "A" | "B" | "C" | "E";
export interface Cara {
  metode: Metode;
  /** Diisi bila bukan menurut volume anggaran */
  target: number | null;
  satuan: string | null;
  /** Bulan sejak dianggap selesai di bawah pagu */
  selesai: number | null;
  alasan: string;
}

export const METODE: Record<Metode, { nama: string; arti: string }> = {
  A: { nama: "Volume", arti: "Yang diterima dibagi volume anggaran. Untuk barang, orang, dan kali kegiatan." },
  B: { nama: "Layanan per bulan", arti: "Layanan yang sudah diterima dibagi jumlahnya setahun. Untuk langganan, sewa, honorarium bulanan, dan jasa tenaga." },
  C: { nama: "Persen selesai", arti: "Kemajuan menurut tahapan pekerjaannya, ditulis bidang. Untuk dokumen, kajian, dan konstruksi." },
  E: { nama: "Nilai diterima", arti: "Nilai yang diterima menurut nota dibagi pagunya. Untuk belanja setahun yang volumenya tidak bisa dirinci, seperti BBM." },
};

export interface ItemFisik {
  id: number; uraian: string; spesifikasi: string; kelompok: string; satuan: string; volume: number; harga: number;
  cara: Cara; bawaan: Metode; ukuran: string; target: number;
  sd_lalu: number; bulan_ini: number | null; bukti: [number, string][]; nilai: number;
}

export const sampai = (i: ItemFisik) => i.sd_lalu + (i.bulan_ini ?? 0);
export const lebih = (i: ItemFisik) => sampai(i) > i.target + 0.005;
/** Paling banyak 100%, walaupun yang diterima melebihi targetnya */
export function persenFisik(i: ItemFisik, bulan: number): number {
  if (i.cara.selesai !== null && i.cara.selesai <= bulan) return 1;
  return i.target > 0 ? Math.min(1, sampai(i) / i.target) : 0;
}

/** Jumlah item menurut statusnya, pengganti angka gabungan per sub kegiatan */
export function statusFisik(item: ItemFisik[], bulan: number) {
  const persen = item.filter(i => i.target > 0).map(i => persenFisik(i, bulan));
  const selesai = persen.filter(p => p >= 0.99995).length, belum = persen.filter(p => p <= 0).length;
  return { selesai, berjalan: persen.length - selesai - belum, belum };
}

export interface FisikGaji { kali: number; setahun: number; }

/**
 * Metode D: pembayaran yang sudah terlaksana dibagi jumlah pembayaran setahun menurut Gaji & TPP,
 * biasanya 14 kali, atau 12 kali untuk iuran. LPJ hanya punya satu angka per bulan, jadi THR dan
 * gaji ke-13 dianggap dibayar bila di bulannya ada realisasi.
 */
export function fisikGaji(k: Kredit, bulan: number, isi: IsianGaji): FisikGaji {
  let kali = 0, setahun = 0, berjalan = 0;
  for (const p of daftarPeriode(isi)) {
    if (/^\d+$/.test(p.id)) berjalan = Number(p.id);
    if (Number(bagianPeriode(k.kode, p.id, isi)) <= 0) continue;
    setahun++;
    if (berjalan <= bulan && (k.bulan[berjalan - 1] ?? 0) > 0) kali++;
  }
  return { kali, setahun };
}
