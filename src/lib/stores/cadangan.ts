import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

export interface CadanganTerakhir {
  waktu: string;
  path: string;
}

/** Cadangan terakhir yang dibuat lewat tombol; undefined berarti belum dimuat. */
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
