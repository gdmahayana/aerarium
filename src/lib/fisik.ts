/** Realisasi fisik: persentase tiap item menurut metodenya, tanpa digabung atau dibobot. */
import { bagianPeriode, daftarPeriode, type IsianGaji } from "$lib/gaji";
import type { Kredit } from "$lib/kredit";

export type Metode = "A" | "B" | "C";
export interface Cara { metode: Metode; target: number | null; alasan: string; }

export const METODE: Record<Metode, { nama: string; arti: string }> = {
  A: { nama: "Volume", arti: "Yang diterima dibagi volume anggaran. Untuk barang, orang, dan kali kegiatan." },
  B: { nama: "Bulan layanan", arti: "Bulan yang layanannya sudah diterima dibagi jumlah bulan setahun. Untuk langganan, sewa, dan jasa tenaga." },
  C: { nama: "Persen selesai", arti: "Kemajuan pekerjaan yang ditulis bidang. Untuk paket, dokumen, konstruksi, dan belanja setahun yang tidak merata seperti BBM." },
};

export interface ItemFisik {
  id: number; uraian: string; spesifikasi: string; kelompok: string; satuan: string; volume: number; harga: number;
  cara: Cara; bawaan: Metode; ukuran: string; target: number;
  sd_lalu: number; bulan_ini: number | null; bukti: [number, string][]; nilai: number;
}

export const sampai = (i: ItemFisik) => i.sd_lalu + (i.bulan_ini ?? 0);
export const lebih = (i: ItemFisik) => sampai(i) > i.target + 0.005;
/** Paling banyak 100%, walaupun yang diterima melebihi targetnya */
export const persenFisik = (i: ItemFisik) => (i.target > 0 ? Math.min(1, sampai(i) / i.target) : 0);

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
