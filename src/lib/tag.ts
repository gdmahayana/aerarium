export type JenisTag = "RKA" | "APBD" | "DPA" | "DPPA" | "PERGESERAN_DPA" | "PERGESERAN_DPPA";

export type KodePejabat = "kepala_daerah" | "dprd" | "sekda" | "ppkd" | "pengguna_anggaran";

/** Urut seperti alur persetujuannya. `dokumen` adalah bukti yang diisi saat mencatat pergeseran. */
export const PEJABAT: Record<KodePejabat, { nama: string; dokumen: string; wajibNomor: boolean }> = {
  kepala_daerah:     { nama: "Kepala Daerah", dokumen: "Ketetapan Kepala Daerah", wajibNomor: true },
  dprd:              { nama: "Pimpinan DPRD (diberi tahu)", dokumen: "Pemberitahuan kepada pimpinan DPRD", wajibNomor: true },
  sekda:             { nama: "Sekretaris Daerah", dokumen: "Persetujuan Sekretaris Daerah", wajibNomor: false },
  ppkd:              { nama: "PPKD", dokumen: "Persetujuan PPKD", wajibNomor: false },
  pengguna_anggaran: { nama: "Pengguna Anggaran", dokumen: "Persetujuan Pengguna Anggaran", wajibNomor: false },
};

export interface Persetujuan {
  pejabat: KodePejabat;
  /** Jenis pergeseran yang disetujui, mis. "Antar objek" */
  jenis: string[];
  nomor: string | null;
  tanggal: string | null;
}

export interface DasarHukum {
  nomor: string | null;
  tanggal: string | null;
  surat_edaran_id: number | null;
  perda_nomor: string | null;
  perda_tanggal: string | null;
  perkada_nomor: string | null;
  perkada_tanggal: string | null;
  persetujuan: Persetujuan[];
}

/** Tag resmi pada satu rekam. Tabelnya di database bernama `penetapan`. */
export interface Penetapan extends DasarHukum {
  id: number;
  anggaran_id: number;
  jenis: JenisTag;
  /** Untuk ditampilkan, mis. "Pergeseran DPA 2" */
  nama: string;
  /** Tag yang digeser; hanya untuk pergeseran */
  dasar_id: number | null;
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
  PERGESERAN_DPA:  { warna: "#0f766e", arti: "Perubahan DPA karena pergeseran sebelum Perubahan APBD" },
  PERGESERAN_DPPA: { warna: "#a21caf", arti: "Perubahan DPPA karena pergeseran setelah Perubahan APBD" },
};

export const adalahPergeseran = (p: { jenis: JenisTag }) => p.jenis.startsWith("PERGESERAN_");

/** DPA, DPPA, dan pergeserannya (terlama dulu), serta nama pergeseran berikutnya. */
export function urutanPergeseran(penetapan: Penetapan[]) {
  const riwayat = penetapan.filter(p => p.jenis !== "RKA" && p.jenis !== "APBD");
  /** Titik awal resmi pergeseran berikutnya */
  const resmi = riwayat.at(-1) ?? null;
  const jenis: JenisTag = resmi?.jenis.endsWith("DPPA") ? "PERGESERAN_DPPA" : "PERGESERAN_DPA";
  const ke = resmi && adalahPergeseran(resmi) ? Number(resmi.nama.split(" ").at(-1)) + 1 : 1;
  return { riwayat, resmi, jenis, nama: `Pergeseran ${jenis === "PERGESERAN_DPPA" ? "DPPA" : "DPA"} ${ke}` };
}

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
  for (const s of p.persetujuan) tambah(PEJABAT[s.pejabat].dokumen, s.nomor, s.tanggal);
  tambah("Perda", p.perda_nomor, p.perda_tanggal);
  tambah("Perkada", p.perkada_nomor, p.perkada_tanggal);
  if (p.jenis !== "APBD" && p.tanggal) baris.push(`Disahkan ${formatTanggal(p.tanggal)}`);
  return baris;
}
