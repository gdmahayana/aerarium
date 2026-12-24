export interface ItemKas {
  id: number; uraian: string; spesifikasi: string | null; satuan: string;
  /** Hasil kali semua koefisien, dan harga sudah termasuk PPN */
  volume: number; harga: number;
  /** Bersatuan Tahun: yang direncanakan nilainya, volumenya boleh pecahan */
  setahun: boolean;
  /** Volume tiap bulan */
  bulan: number[];
}
export interface BarisKas { kode: string; uraian: string; anggaran: number; bulan: number[]; semula: number[] | null; item: ItemKas[]; sesuai: boolean; }
export interface SubKas { kode: string; uraian: string; rekening: BarisKas[]; }
export interface AnggaranKas {
  tahun: number;
  dasar: { nama: string; penetapan_id: number | null; tanggal: string | null };
  sub: SubKas[];
  catatan: { id: number; nama: string; tanggal: string; total: number }[];
  sudah_dicatat: boolean;
  nama_semula: string | null;
}

export const jumlah = (n: number[]) => n.reduce((a, b) => a + b, 0);
/** Positif berarti belum dibagi, minus berarti melebihi anggarannya */
export const selisihKas = (b: BarisKas) => b.anggaran - jumlah(b.bulan);
/** Volume yang belum dibagi; beda yang hanya sisa pecahan dianggap nol */
export function sisaItem(it: ItemKas) {
  const sisa = it.volume - jumlah(it.bulan);
  return Math.abs(sisa) < 1e-6 || (it.setahun && Math.abs(sisa * it.harga) < 1) ? 0 : sisa;
}
export const kasKosong = (b: BarisKas) => b.anggaran > 0 && jumlah(b.bulan) === 0;
export const bergeser = (b: BarisKas) => !!b.semula && b.semula.some((n, i) => n !== b.bulan[i]);

/** Aturannya hanya menyebut batas waktu untuk DPA, tidak untuk pergeseran atau DPPA */
export const batasKas = (kas: AnggaranKas) =>
  kas.dasar.nama === "DPA" ? ". Batas penyampaiannya ke Kuasa BUD 3 hari sejak DPA disahkan" : "";

/** Keadaan anggaran kas dalam satu kalimat, untuk halaman Anggaran. Null bila sudah beres. */
export function kasPerluDikerjakan(kas: AnggaranKas): string | null {
  if (kas.sudah_dicatat) return null;
  const baris = kas.sub.flatMap(s => s.rekening);
  if (baris.every(b => jumlah(b.bulan) === 0)) return `Belum dibagi per bulan${batasKas(kas)}`;
  const beda = baris.filter(b => !b.sesuai).length;
  return beda ? `${beda} rekening belum sama dengan ${kas.dasar.nama}` : `Sudah sama dengan ${kas.dasar.nama}, tetapi belum dicatat`;
}
