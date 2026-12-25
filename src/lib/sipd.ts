import { invoke } from "@tauri-apps/api/core";
import type { Kecil } from "$lib/anggap";
import type { KodeShs } from "$lib/shs";
import type { PilihanSumber } from "$lib/sumber";

export type StatusSipd = "belum_diinput" | "berbeda" | "hanya_sipd" | "selesai";

export interface SisiSipd {
  koefisien: string;
  koef: [number, string][];
  harga: number;
  ppn: number;
  total: number;
}

export interface ItemSipd {
  status: StatusSipd;
  dugaan: boolean;
  kunci: string;
  diketik: boolean;
  /** Pernah ditandai diketik, tetapi ekspor sesudahnya belum menunjukkannya */
  tanda_gugur: boolean;
  /** Perubahannya sudah ada di ekspor SIPD */
  terlihat: boolean;
  objek: string | null;
  gaji: boolean;
  jenis_kelompok: string;
  shs: KodeShs | null;
  kode_rekening: string;
  uraian_rekening: string;
  sumber_dana: string;
  /** Kode sumber dana di SIPD, bila sudah diketahui */
  kode_dana: string | null;
  kelompok: string;
  keterangan: string;
  uraian: string;
  spesifikasi: string;
  rencana: SisiSipd | null;
  sipd: SisiSipd | null;
  /** `kecil` terisi bila perbedaannya boleh dianggap sama */
  beda: { isian: string; sipd: string; rencana: string; kecil: Kecil | null }[];
  /** Perbedaan yang sudah dikonfirmasi sama */
  dianggap: Kecil[];
}

export interface SubSipd {
  kode: string;
  uraian: string;
  di_rencana: boolean;
  total_rencana: number;
  /** null berarti isi SIPD-nya belum diketahui */
  total_sipd: number | null;
  unggahan: { id: number; nama_berkas: string; waktu_ekspor: string; lebih_lama: number } | null;
  item: ItemSipd[];
  /** Item yang harus dihapus dan sudah tidak ada lagi di ekspor */
  terhapus: ItemSipd[];
}

export interface HasilSipd {
  label_rencana: string;
  total_rencana: number;
  sub_kegiatan: SubSipd[];
}

export function cocokkanSipd(pilihan: PilihanSumber[], rencana: string, dasar: string) {
  const cari = (kunci: string) => pilihan.find(p => p.kunci === kunci)?.sumber ?? null;
  return invoke<HasilSipd>("cocokkan_sipd", { rencana: cari(rencana), dasar: cari(dasar) });
}

/** Perbedaan di item ini yang boleh dianggap sama. */
export const kecilItem = (i: ItemSipd) => i.beda.flatMap(b => b.kecil ?? []);

/** Waktu setempat dalam bentuk isian datetime-local, `YYYY-MM-DDTHH:MM`. */
export function isianWaktu(ms: number) {
  return new Date(ms - new Date(ms).getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

/** Waktu ekspor yang tersimpan, untuk dibaca orang. */
export function tulisWaktu(s: string) {
  return new Date(s).toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
}

/** Pengaruh item ini terhadap total rincian di SIPD bila sudah diketik. */
export const pengaruh = (i: ItemSipd) => (i.rencana?.total ?? 0) - (i.sipd?.total ?? 0);

/** Selisih bertanda, "sama" bila di bawah satu rupiah. */
export function tulisSelisih(n: number) {
  const rp = new Intl.NumberFormat("id-ID", { style: "currency", currency: "IDR", maximumFractionDigits: 0 });
  return Math.abs(n) < 0.5 ? "sama" : `${n > 0 ? "+" : "−"}${rp.format(Math.abs(n))}`;
}
