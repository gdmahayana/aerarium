import { writable } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

/** Nama menurut Master Data. Kuncinya kode tanpa nol di depan, sama dengan kunci_kode di Rust. */
export interface NamaJalur { program: Record<string, string>; kegiatan: Record<string, string>; }
export interface Tingkat { kode: string; nama: string; }

export const namaJalur = writable<NamaJalur>({ program: {}, kegiatan: {} });

export async function segarkanJalur() {
  namaJalur.set(await invoke<NamaJalur>("get_nama_jalur"));
}

const kunci = (kode: string) => kode.trim().split(".").map(b => b.trim().replace(/^0+/, "")).join(".");

/** Program dan kegiatan dari kode sub kegiatan (6 bagian) atau kode kegiatan (5 bagian) */
export function jalur(nama: NamaJalur, kode: string | null | undefined): { program: Tingkat; kegiatan: Tingkat } | null {
  const b = (kode ?? "").trim().split(".");
  if (b.length !== 5 && b.length !== 6) return null;
  const tingkat = (peta: Record<string, string>, n: number) => {
    const k = b.slice(0, n).join(".");
    return { kode: k, nama: peta[kunci(k)] ?? k };
  };
  return { program: tingkat(nama.program, 3), kegiatan: tingkat(nama.kegiatan, 5) };
}
