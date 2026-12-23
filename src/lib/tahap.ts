import type { JenisTag, Penetapan } from "./tag";

export type KunciLangkah = "bebas" | "ppas" | "rka" | "apbd" | "dpa" | "dppa";

export interface Langkah {
  kunci: KunciLangkah;
  label: string;
  arti: string;
  warna: string;
  /** Nilai kolom `tahap` di database yang mewakili langkah ini. APBD dan DPA ditentukan oleh tagnya. */
  tahap: string;
  /** Tag yang menandai langkah ini punya dasar hukum */
  tag: JenisTag | null;
}

/** Garis penyusunan anggaran, berurutan. Menyatukan kolom `tahap` dan tag resmi. */
export const LANGKAH: Langkah[] = [
  { kunci: "bebas", label: "Bebas", warna: "#6b7280", tahap: "bebas", tag: null,
    arti: "Menyusun bebas sebelum ada angka acuan. Harga boleh memakai SHS rencana atau resmi." },
  { kunci: "ppas", label: "PPAS", warna: "#2563eb", tahap: "ppas", tag: null,
    arti: "Prioritas dan Plafon Anggaran Sementara. Pagu tiap sub kegiatan mulai mengikuti plafon ini." },
  { kunci: "rka", label: "RKA", warna: "#7c3aed", tahap: "rka", tag: "RKA",
    arti: "Rencana Kerja dan Anggaran. Rincian belanja disusun berdasarkan Surat Edaran Kepala Daerah, lalu disampaikan ke TAPD." },
  { kunci: "apbd", label: "APBD", warna: "#92400e", tahap: "rka", tag: "APBD",
    arti: "Anggaran ditetapkan dengan Perda APBD dan Perkada Penjabaran, setelah hasil evaluasi RAPBD disesuaikan." },
  { kunci: "dpa", label: "DPA", warna: "#065f46", tahap: "rka", tag: "DPA",
    arti: "Dokumen Pelaksanaan Anggaran, disahkan PPKD setelah APBD ditetapkan. Sesudah ini perubahan isi dicatat sebagai pergeseran." },
  { kunci: "dppa", label: "DPPA", warna: "#b45309", tahap: "perubahan", tag: "DPPA",
    arti: "Dokumen Pelaksanaan Perubahan Anggaran, disahkan PPKD setelah Perubahan APBD ditetapkan." },
];

/** Langkah terjauh yang sudah dicapai, menurut tahap yang dipilih dan tag yang sudah dibuat. */
export function posisiSekarang(tahap: string, penetapan: Pick<Penetapan, "jenis">[]): Langkah {
  const capaian = LANGKAH.map((l, i) =>
    (l.tag === null || l.tag === "RKA" || l.tag === "DPPA") && l.tahap === tahap
    || penetapan.some(p => p.jenis === l.tag) ? i : 0);
  return LANGKAH[Math.max(...capaian)];
}

/** Nama tahap yang tersimpan di rekam */
export const namaTahap = (tahap: string) =>
  tahap === "perubahan" ? "Perubahan" : LANGKAH.find(l => l.tahap === tahap)?.label ?? tahap;
