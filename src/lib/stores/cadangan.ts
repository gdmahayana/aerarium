import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

export interface CadanganTerakhir {
  waktu: string;
  path: string;
}

export interface CadanganOtomatis {
  folder: string;
  /** Sebab percobaan terakhir gagal */
  gagal: string | null;
}

/** null berarti cadangan harian dimatikan; undefined berarti belum dimuat */
export const cadanganOtomatis = writable<CadanganOtomatis | null | undefined>(undefined);

/** Perbarui cadangan hari ini bila perlu. Backend yang menentukan sudah waktunya atau belum. */
export async function jalankanCadanganOtomatis() {
  cadanganOtomatis.set(await invoke<CadanganOtomatis | null>("jalankan_cadangan_otomatis"));
  await segarkanCadangan();
}

/** Cadangan terakhir, otomatis maupun lewat tombol; undefined berarti belum dimuat. */
export const cadanganTerakhir = writable<CadanganTerakhir | null | undefined>(undefined);

export async function segarkanCadangan() {
  cadanganTerakhir.set(await invoke<CadanganTerakhir | null>("get_cadangan_terakhir"));
}

/** Jumlah pergantian tanggal sejak waktu SQLite (UTC), menurut kalender setempat. */
function hariSejak(waktu: string) {
  const tengahMalam = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const selisih = tengahMalam(new Date()) - tengahMalam(new Date(waktu.replace(" ", "T") + "Z"));
  return Math.max(0, Math.round(selisih / 86_400_000));
}

/** Umur cadangan untuk ditampilkan, dan apakah sudah waktunya mencadangkan lagi. */
export function umurCadangan(c: CadanganTerakhir | null): { teks: string; perlu: boolean } {
  if (!c) return { teks: "belum pernah", perlu: true };
  const hari = hariSejak(c.waktu);
  return {
    teks: hari === 0 ? "hari ini" : hari === 1 ? "kemarin" : `${hari} hari lalu`,
    perlu: hari >= 7,
  };
}
