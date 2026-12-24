/** Hitungan gaji dan TPP setahun per rekening. Semua isian berupa teks angka dari InputRupiah. */

export interface IsianGaji {
  kali_gaji: string;
  kali_iuran: string;
  kali_tpp: string;
  cadangan_gaji: string;
  cadangan_tpp: string;
  tarif_kesehatan: string;
  tarif_kecelakaan: string;
  tarif_kematian: string;
  /** Iuran kesehatan sekali bayar yang berasal dari TPP */
  kesehatan_tpp_pns: string;
  kesehatan_tpp_pppk: string;
  /** Per kode rekening: jumlah sekali bayar, dan rencana setahun bila ditimpa */
  sekali: Record<string, string>;
  rencana: Record<string, string>;
}

export const ISIAN_BAWAAN: IsianGaji = {
  kali_gaji: "14", kali_iuran: "12", kali_tpp: "14",
  cadangan_gaji: "2.5", cadangan_tpp: "2.5",
  tarif_kesehatan: "4", tarif_kecelakaan: "0.24", tarif_kematian: "0.72",
  kesehatan_tpp_pns: "", kesehatan_tpp_pppk: "",
  sekali: {}, rencana: {},
};

export interface BarisHitungan {
  /** Terisi dari tarif, dipakai selama tidak diketik sendiri */
  otomatis: number | null;
  sekali: number | null;
  kali: number;
  kebutuhan: number | null;
  /** Kebutuhan ditambah cadangan, sebelum ditimpa */
  hitungan: number | null;
  /** Yang masuk ke rincian; null berarti rekening ini tidak diubah */
  rencana: number | null;
}

const angka = (teks: string | undefined) => (teks ? Number(teks) : null);
const persen = (dasar: number, tarif: string) => Math.round((dasar * (angka(tarif) ?? 0)) / 100);

/** PPh diisi sejumlah setahun karena besarnya tidak sama tiap bulan */
export const isiSetahun = (kode: string) => kode.startsWith("5.1.01.01.007");
export const adalahTpp = (kode: string) => kode.startsWith("5.1.01.02");

function iuranOtomatis(kode: string, isi: IsianGaji): number | null {
  const pegawai = kode.slice(-5);
  const bayar = (kelompok: string) => angka(isi.sekali[`5.1.01.01.${kelompok}.${pegawai}`]);
  const pokok = bayar("001");
  if (pokok === null) return null;
  switch (kode.slice(0, 13)) {
    case "5.1.01.01.009": {
      const dasar = ["001", "002", "003", "004", "005"].reduce((n, k) => n + (bayar(k) ?? 0), 0);
      return persen(dasar, isi.tarif_kesehatan) + (angka(pegawai === "00001" ? isi.kesehatan_tpp_pns : isi.kesehatan_tpp_pppk) ?? 0);
    }
    case "5.1.01.01.010": return persen(pokok, isi.tarif_kecelakaan);
    case "5.1.01.01.011": return persen(pokok, isi.tarif_kematian);
    default: return null;
  }
}

function kaliBayar(kode: string, isi: IsianGaji): number {
  if (isiSetahun(kode)) return 1;
  if (adalahTpp(kode)) return angka(isi.kali_tpp) ?? 0;
  return angka(/^5\.1\.01\.01\.(009|010|011)/.test(kode) ? isi.kali_iuran : isi.kali_gaji) ?? 0;
}

export function hitungGaji(kode: string, isi: IsianGaji): BarisHitungan {
  const otomatis = iuranOtomatis(kode, isi);
  const sekali = angka(isi.sekali[kode]) ?? otomatis;
  const kali = kaliBayar(kode, isi);
  const kebutuhan = sekali === null ? null : sekali * kali;
  const cadangan = angka(adalahTpp(kode) ? isi.cadangan_tpp : isi.cadangan_gaji) ?? 0;
  let hitungan = kebutuhan;
  if (kebutuhan !== null && cadangan > 0) {
    // Dibulatkan ke atas ke ribuan; sisa pecahan biner tidak boleh menambah seribu
    const penuh = Math.round(kebutuhan * (100 + cadangan)) / 100;
    hitungan = Math.ceil(penuh / 1000) * 1000;
  }
  return { otomatis, sekali, kali, kebutuhan, hitungan, rencana: angka(isi.rencana[kode]) ?? hitungan };
}
