export interface AncerAncer { id: number; kelompok: string | null; uraian: string; pagu: number; }
export interface Tempelan { baris: BarisAncer[]; total: number | null; }
export interface BarisAncer { kelompok: string | null; uraian: string; pagu: number; }
export interface ItemBelanja { id: number; uraian: string; jumlah: number; ancer_id: number | null; }
/** Satu rekening di satu sub kegiatan */
export interface Belanja {
  rincian_rekening_id: number;
  sub_id: number;
  sub_kode: string;
  sub_uraian: string;
  rekening_kode: string;
  rekening_uraian: string;
  item: ItemBelanja[];
}
export interface SubAncer { id: number; master_id: number; kode: string; uraian: string; program_kode: string; program_uraian: string; ikut: boolean; }
/** `belanja` hanya dari sub kegiatan yang ikut */
export interface DaftarAncer { tahap_awal: boolean; pakai: boolean; total: number | null; ancer: AncerAncer[]; sub: SubAncer[]; belanja: Belanja[]; }

export const jumlah = (item: ItemBelanja[]) => item.reduce((n, i) => n + i.jumlah, 0);

/** Total yang terpakai tiap ancer-ancer, dari semua sub kegiatan. */
export function terpakai(belanja: Belanja[]): Map<number, number> {
  const hasil = new Map<number, number>();
  for (const i of belanja.flatMap(b => b.item))
    if (i.ancer_id !== null) hasil.set(i.ancer_id, (hasil.get(i.ancer_id) ?? 0) + i.jumlah);
  return hasil;
}

export function tulisPersen(bagian: number, total: number): string {
  if (total <= 0) return bagian > 0 ? "tanpa batas" : "0%";
  return `${new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 }).format(bagian / total * 100)}%`;
}

export const melebihi = (bagian: number, batas: number) => bagian > batas + 0.5;

const UMUM = new Set(["belanja", "untuk", "dan", "kegiatan", "kantor", "alat", "bahan", "bulan", "lainnya"]);
const kataPenting = (s: string) => s.toLowerCase().split(/[^a-z0-9]+/).filter(k => k.length > 2 && !UMUM.has(k));

/** Seberapa mirip nama rekening dengan uraian ancer-ancer, untuk mendahulukan yang mungkin cocok. */
export function kemiripan(uraian: string, rekening: string): number {
  const kata = kataPenting(uraian), nama = new Set(kataPenting(rekening));
  return kata.length ? kata.filter(k => nama.has(k)).length / kata.length : 0;
}
