/** Realisasi fisik: persentase tiap item menurut metodenya, lalu digabung per sub kegiatan dan tingkat di atasnya. */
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

export type Gabungan = "pagu" | "rata" | "tidak";
/** Satu item, rekening gaji, atau sub kegiatan yang ikut digabung */
export interface Bagian { pagu: number; persen: number; gaji?: boolean; }

/**
 * Cara menggabungkan item menjadi satu angka per sub kegiatan, dan sub kegiatan menjadi angka
 * kegiatan, program, atau bidang. Kalau daerah menetapkan cara lain, tambahkan di sini dan di GABUNGAN (realisasi_fisik.rs).
 */
export const GABUNGAN: Record<Gabungan, { nama: string; arti: string; hitung: ((b: Bagian[]) => number) | null }> = {
  pagu: {
    nama: "Bobot pagu", arti: "Yang pagunya besar lebih menentukan hasilnya.",
    hitung: b => b.reduce((n, x) => n + x.pagu * x.persen, 0) / b.reduce((n, x) => n + x.pagu, 0),
  },
  rata: { nama: "Rata-rata biasa", arti: "Semuanya dihitung sama, berapa pun pagunya.", hitung: b => b.reduce((n, x) => n + x.persen, 0) / b.length },
  tidak: { nama: "Tidak digabung", arti: "Hanya jumlah item menurut statusnya.", hitung: null },
};

/** null bila tidak digabung atau tidak ada yang bisa dihitung */
export function gabungFisik(bagian: Bagian[], cara: Gabungan): number | null {
  const hasil = GABUNGAN[cara].hitung?.(bagian);
  return hasil === undefined || !Number.isFinite(hasil) ? null : hasil;
}

/** Item yang masih ada di anggaran */
export const bagianItem = (item: ItemFisik[], bulan: number): Bagian[] =>
  item.filter(i => i.target > 0).map(i => ({ pagu: i.volume * i.harga, persen: persenFisik(i, bulan) }));

/** Dua desimal, dan yang belum selesai tidak pernah dibulatkan menjadi 100% */
export const persenLaporan = (n: number) =>
  new Intl.NumberFormat("id-ID", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(n < 1 ? Math.min(99.99, n * 100) : n * 100);

/** Jumlah item menurut statusnya */
export function statusFisik(bagian: Bagian[]) {
  const persen = bagian.map(b => b.persen);
  const selesai = persen.filter(p => p >= 0.99995).length, belum = persen.filter(p => p <= 0).length;
  return { selesai, berjalan: persen.length - selesai - belum, belum };
}

export type Status = ReturnType<typeof statusFisik>;
export interface Angka {
  pagu: number;
  /** null bila LPJ-nya belum ada */
  realisasi: number | null;
  /** null bila tidak digabung atau tidak ada itemnya */
  fisik: number | null;
  status: Status;
}
export interface SubDigabung extends Angka {
  /** Bagian selain gaji dan TPP; null bila seluruhnya gaji */
  biasa: Angka | null;
  gaji: boolean;
}
export interface AngkaGabungan extends Angka {
  sub: number;
  /** Sub kegiatan tanpa angka fisik, jadi tidak ikut menentukan fisiknya */
  tanpaFisik: number;
  /** null bila tidak ada gajinya, atau isinya hanya gaji */
  tanpaGaji: Angka | null;
}

function jumlahkan(sub: Angka[], cara: Gabungan): Angka {
  const total = (ambil: (a: Angka) => number) => sub.reduce((n, a) => n + ambil(a), 0);
  return {
    pagu: total(a => a.pagu),
    realisasi: sub.some(a => a.realisasi !== null) ? total(a => a.realisasi ?? 0) : null,
    fisik: gabungFisik(sub.flatMap(a => a.fisik === null ? [] : [{ pagu: a.pagu, persen: a.fisik }]), cara),
    status: { selesai: total(a => a.status.selesai), berjalan: total(a => a.status.berjalan), belum: total(a => a.status.belum) },
  };
}

/** Angka kegiatan, program, atau bidang dari sub kegiatannya, jadi bisa dihitung ulang dari tabelnya */
export function gabungSub(sub: SubDigabung[], cara: Gabungan): AngkaGabungan {
  const biasa = sub.flatMap(s => s.biasa ?? []);
  return {
    ...jumlahkan(sub, cara), sub: sub.length, tanpaFisik: sub.filter(s => s.fisik === null).length,
    tanpaGaji: biasa.length && sub.some(s => s.gaji) ? jumlahkan(biasa, cara) : null,
  };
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
