import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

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

/** Uji coba yang sedang dikerjakan di tahun aktif; null berarti anggaran utama. */
export const ujiCobaAktif = writable<UjiCoba | null>(null);

export async function segarkanUjiCobaAktif() {
  const tahun = await invoke<{ id: number; aktif: boolean }[]>("get_tahun_anggaran");
  const aktif = tahun.find((t) => t.aktif);
  if (!aktif) return ujiCobaAktif.set(null);
  const anggaran = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: aktif.id });
  ujiCobaAktif.set(await invoke<UjiCoba | null>("get_uji_coba_aktif", { anggaranId: anggaran.id }));
}
