export interface KelompokAset { kode: string; uraian: string; jenis: string; kunci_rekening: string; }
export interface Saran { kunci_rekening: string; kode: string; jenis: string; sumber: "shs" | "usulan"; jumlah: number; }
export interface BarisUsulan {
  kode: string; uraian: string; spesifikasi: string; satuan: string; harga: number | null;
  rekening: string; kelompok: string; sudah_resmi: boolean;
}
export interface Usulan {
  id: number; nomor: string; judul: string; nama: string; jabatan: string; opd: string; singkatan: string;
  diajukan: boolean; baris: BarisUsulan[];
}
export interface Calon {
  uraian: string; spesifikasi: string; satuan: string; harga: number; rekening: string;
  harga_resmi: number[]; sub: string[]; sudah_diusulkan: boolean;
}

/** Nomor di kolom Kelompok pada berkas usulan. */
export const NOMOR_KELOMPOK: Record<string, number> = { SSH: 1, HSPK: 2, ASB: 3, SBU: 4 };

/** Kode tanpa nol di depan, sama dengan `kunci_kode` di Rust. */
export const kunciKode = (kode: string) =>
  kode.trim().split(".").map((b) => b.trim().replace(/^0+(?=.)/, "")).join(".");

export const REKENING_SIPD = /^\d\.\d\.\d{2}\.\d{2}\.\d{3}\.\d{5}$/;

export class RujukanKelompok {
  private menurutKode = new Map<string, KelompokAset>();
  private menurutRekening = new Map<string, KelompokAset[]>();
  private saran = new Map<string, Saran[]>();

  constructor(readonly daftar: KelompokAset[], saran: Saran[]) {
    for (const d of daftar) {
      this.menurutKode.set(d.kode, d);
      if (d.kunci_rekening) this.menurutRekening.set(d.kunci_rekening, [...(this.menurutRekening.get(d.kunci_rekening) ?? []), d]);
    }
    for (const s of saran) this.saran.set(s.kunci_rekening, [...(this.saran.get(s.kunci_rekening) ?? []), s]);
  }

  cari(kode: string) { return this.menurutKode.get(kode.trim()); }

  /** Pasangan rekening ini menurut daftar kodefikasi. */
  pasangan(rekening: string) { return rekening.trim() ? this.menurutRekening.get(kunciKode(rekening)) ?? [] : []; }

  /** Yang pernah dipakai untuk rekening ini di SHS resmi atau usulan lain. */
  pernahDipakai(rekening: string) { return rekening.trim() ? this.saran.get(kunciKode(rekening)) ?? [] : []; }
}

/** Isi kode kelompok hanya bila daftar kodefikasi memasangkannya dengan tepat satu kelompok. */
export function isiKelompok(b: BarisUsulan, rujukan: RujukanKelompok) {
  const p = rujukan.pasangan(b.rekening);
  if (p.length !== 1) return;
  b.kode = p[0].kode;
  b.kelompok = p[0].jenis;
}

/** Isian yang masih kosong atau tidak sesuai bentuknya. */
export function kekurangan(b: BarisUsulan): string[] {
  const hasil: string[] = [];
  if (!b.uraian.trim()) hasil.push("uraian");
  if (!b.satuan.trim()) hasil.push("satuan");
  if (!b.harga) hasil.push("harga");
  if (!REKENING_SIPD.test(b.rekening.trim())) hasil.push("rekening");
  if (!/^\d(\.\d+){5}$/.test(b.kode.trim())) hasil.push("kode kelompok aset");
  if (!b.kelompok) hasil.push("jenis");
  return hasil;
}

export function namaBerkas(u: Usulan, tahun: number): string {
  const nama = [`${u.singkatan.trim() ? u.singkatan.trim() + "_" : ""}SHS ${tahun}`, u.nomor.trim(), u.judul.trim()].filter(Boolean).join(" ");
  // Tanda ini tidak boleh ada di nama berkas Windows
  return nama.replace(/[\\/:*?"<>|]+/g, "-") + ".xlsx";
}
