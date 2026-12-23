export type JenisTag = "RKA" | "APBD" | "DPA" | "DPPA";

export interface DasarHukum {
  nomor: string | null;
  tanggal: string | null;
  surat_edaran_id: number | null;
  perda_nomor: string | null;
  perda_tanggal: string | null;
  perkada_nomor: string | null;
  perkada_tanggal: string | null;
}

/** Tag resmi pada satu rekam. Tabelnya di database bernama `penetapan`. */
export interface Penetapan extends DasarHukum {
  id: number;
  anggaran_id: number;
  jenis: JenisTag;
  /** Bagian dasar hukum yang belum ada; hanya terjadi pada penetapan lama */
  kurang: string[];
  created_at: string;
  rekam_id: number | null;
  sampai_item: boolean;
}

export interface SuratEdaran {
  id: number;
  anggaran_id: number;
  jenis: string;
  nomor: string;
  tanggal: string;
  catatan: string | null;
}

export const JENIS_TAG: Record<JenisTag, { warna: string; arti: string }> = {
  RKA:  { warna: "#1d4ed8", arti: "RKA yang disusun berdasarkan Surat Edaran Kepala Daerah" },
  APBD: { warna: "#92400e", arti: "APBD ditetapkan dengan Perda dan Perkada Penjabaran" },
  DPA:  { warna: "#065f46", arti: "DPA disahkan PPKD setelah APBD ditetapkan" },
  DPPA: { warna: "#6b21a8", arti: "DPPA disahkan PPKD setelah Perubahan APBD ditetapkan" },
};

/** "2026-12-30" menjadi "30 Des 2026" */
export function formatTanggal(s: string | null) {
  if (!s) return "";
  const d = new Date(s.slice(0, 10) + "T00:00:00");
  return isNaN(d.getTime()) ? s : d.toLocaleDateString("id-ID", { dateStyle: "medium" });
}

/** Dasar hukum yang sudah terisi, satu baris per dokumen. */
export function barisDasar(p: Penetapan): string[] {
  if (p.jenis === "RKA") return [`SE ${p.nomor ?? ""}, ${formatTanggal(p.tanggal)}`];
  const baris: string[] = [];
  const tambah = (nama: string, nomor: string | null, tanggal: string | null) => {
    if (nomor || tanggal) baris.push([`${nama} ${nomor ?? ""}`.trim(), formatTanggal(tanggal)].filter(Boolean).join(", "));
  };
  tambah("Perda", p.perda_nomor, p.perda_tanggal);
  tambah("Perkada", p.perkada_nomor, p.perkada_tanggal);
  if (p.jenis !== "APBD" && p.tanggal) baris.push(`Disahkan ${formatTanggal(p.tanggal)}`);
  return baris;
}
