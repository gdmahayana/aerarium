import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { urutanPergeseran, type Penetapan } from "$lib/tag";
import { toast } from "./toast";

export interface Ringkasan {
  total_pagu: number;
  total_rincian: number;
  jumlah_sub_kegiatan: number;
  jumlah_item: number;
}

export interface UjiCoba {
  id: number;
  anggaran_id: number;
  nama: string;
  rekam_dasar_id: number | null;
  ringkasan: Ringkasan;
  created_at: string;
  updated_at: string;
}

export interface Rekam {
  id: number;
  anggaran_id: number;
  uji_coba_id: number | null;
  induk_id: number | null;
  jenis: "manual" | "otomatis" | "penetapan";
  pesan: string | null;
  /** null untuk rekam sebelum tahap ikut dicatat */
  tahap: string | null;
  ringkasan: Ringkasan;
  created_at: string;
}

export interface RuangKerja {
  uji_coba_aktif_id: number | null;
  utama: Ringkasan;
  uji_coba: UjiCoba[];
  rekam: Rekam[];
  belum_direkam: boolean;
}

export interface HasilMuat {
  shs_dilepas: number;
  realisasi_hilang: number;
}

/** Beri tahu hasil penggantian isi anggaran, termasuk hal yang perlu diperiksa. */
export function kabariHasilMuat(sukses: string, hasil: HasilMuat) {
  toast.success(sukses);
  if (hasil.realisasi_hilang > 0)
    toast.warning(`${hasil.realisasi_hilang} item yang sudah ada realisasinya tidak ada di isi ini. Isi sebelumnya masih tersimpan di daftar rekam.`, 10000);
  if (hasil.shs_dilepas > 0)
    toast.warning(`${hasil.shs_dilepas} item tidak lagi terhubung ke SHS karena SHS-nya sudah dihapus. Uraian dan harganya tetap.`, 10000);
}

/** Uji coba yang sedang dikerjakan di tahun aktif; null berarti anggaran utama. */
export const ujiCobaAktif = writable<UjiCoba | null>(null);

/** Pergeseran baru berlaku setelah ada DPA. */
export const adaDpa = writable(false);

export async function segarkanUjiCobaAktif() {
  const tahun = await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran");
  const aktif = tahun.find((t) => t.aktif);
  if (!aktif) {
    adaDpa.set(false);
    return ujiCobaAktif.set(null);
  }
  const anggaran = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: aktif.id });
  ujiCobaAktif.set(await invoke<UjiCoba | null>("get_uji_coba_aktif", { anggaranId: anggaran.id }));
  const tag = await invoke<Penetapan[]>("get_penetapan", { anggaranId: anggaran.id });
  adaDpa.set(urutanPergeseran(tag).resmi !== null);
}
