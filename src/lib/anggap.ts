import { invoke } from "@tauri-apps/api/core";

/** Perbedaan teks yang nominalnya sama, jadi boleh dianggap sama. */
export interface Kecil {
  kunci: string;
  /** Sama untuk perbedaan sejenis di rekening atau sub kegiatan lain */
  jenis: string;
  teks: string;
}

export function aturAnggapSama(anggaranId: number, kecil: Kecil[], sama: boolean) {
  return invoke("atur_anggap_sama", { anggaranId, kunci: [...new Set(kecil.map(k => k.kunci))], sama });
}
