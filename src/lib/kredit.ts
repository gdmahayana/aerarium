/** Perkiraan kecukupan pagu tiap rekening sampai akhir tahun, dari LPJ bulanan SIPD. */
import { daftarPeriode, hitungGaji, PILIHAN_BULAN, rencanaPeriode, type IsianGaji } from "$lib/gaji";

export interface Kredit {
  kode_sub: string; uraian_sub: string; kode: string; uraian: string;
  pagu_sipd: number | null; pagu_rincian: number | null;
  /** Sampai bulan laporan terakhir */
  realisasi: number;
  /** null bila laporan bulan itu belum diunggah */
  bulan: (number | null)[];
  /** Kebutuhan setahun yang ditulis sendiri */
  kebutuhan: number | null;
}
export interface DaftarKredit {
  uji_coba: string | null;
  laporan: { bulan: number; diunggah: string }[];
  baris: Kredit[];
}

export const namaBulan = (bulan: number) => PILIHAN_BULAN[bulan - 1].nama;

/** Dari mana perkiraan sisa tahun ini berasal */
export type Dasar = "ditulis" | "gaji" | "gaji_biasa" | "rutin" | "selesai" | "belum";
export type Status = "lewat" | "kurang" | "belum" | "cukup";

export interface Jaga {
  pagu: number;
  sisa_pagu: number;
  dasar: Dasar;
  /** Perkiraan otomatis setahun, dipakai selama tidak ditulis sendiri */
  otomatis: number | null;
  setahun: number | null;
  /** Pagu dikurangi kebutuhan setahun; minus berarti kurang */
  sisa_akhir: number | null;
  status: Status;
  /** Bulan pertama yang tidak lagi tertutup pagu, bila bisa diketahui */
  habis: string | null;
}

/**
 * Belanja disebut rutin bila terlihat dibayar di sedikitnya tiga bulan, dan di separuh atau
 * lebih bulan yang laporannya ada. Belanja sekali beli tidak boleh diteruskan rata-ratanya.
 */
export function rutin(bulan: (number | null)[]): boolean {
  const ada = bulan.filter(n => n !== null);
  const dibayar = ada.filter(n => n > 0).length;
  return dibayar >= 3 && dibayar * 2 >= ada.length;
}

/** Nilai tengah bulan yang dibayar, supaya THR dan gaji ke-13 tidak ikut diteruskan tiap bulan. */
function bulanBiasa(bulan: (number | null)[]): number {
  const urut = bulan.filter(n => n !== null && n > 0).sort((a, b) => a! - b!) as number[];
  const tengah = Math.floor(urut.length / 2);
  return urut.length % 2 ? urut[tengah] : (urut[tengah - 1] + urut[tengah]) / 2;
}

const adalahGaji = (kode: string) => /^5\.1\.01\.0[12]/.test(kode);

export function jaga(k: Kredit, pagu: number, terakhir: number, gaji: IsianGaji | null): Jaga {
  // Kebutuhan tiap bulan sesudah laporan terakhir; null bila belum bisa diperkirakan
  let sisa: number[] | null = null;
  let dasar: Dasar = "belum";
  if (terakhir >= 12) [sisa, dasar] = [[], "selesai"];
  else if (gaji && adalahGaji(k.kode) && hitungGaji(k.kode, gaji).kebutuhan !== null) {
    sisa = Array(12 - terakhir).fill(0);
    let bulan = 0;
    for (const p of daftarPeriode(gaji)) {
      // THR dan gaji ke-13 mengikuti bulan yang mendahuluinya di daftar
      if (/^\d+$/.test(p.id)) bulan = Number(p.id);
      if (bulan > terakhir) sisa[bulan - terakhir - 1] += rencanaPeriode(k.kode, p.id, gaji) ?? 0;
    }
    dasar = "gaji";
  } else if (rutin(k.bulan)) {
    const gajian = adalahGaji(k.kode);
    sisa = Array(12 - terakhir).fill(gajian ? bulanBiasa(k.bulan) : Math.max(0, k.realisasi / terakhir));
    dasar = gajian ? "gaji_biasa" : "rutin";
  }

  const otomatis = sisa && k.realisasi + sisa.reduce((a, b) => a + b, 0);
  // Yang sudah dibelanjakan tidak bisa kurang dari kebutuhannya
  const setahun = k.kebutuhan !== null ? Math.max(k.kebutuhan, k.realisasi) : otomatis;
  if (k.kebutuhan !== null) dasar = "ditulis";
  const lebih = (n: number) => n > pagu + 0.5;
  let habis: string | null = null;
  if (dasar !== "ditulis" && sisa) {
    let jumlah = k.realisasi;
    const ke = sisa.findIndex(n => lebih(jumlah += n));
    if (ke >= 0 && !lebih(k.realisasi)) habis = namaBulan(terakhir + 1 + ke);
  }
  return {
    pagu, sisa_pagu: pagu - k.realisasi, dasar, otomatis, setahun,
    sisa_akhir: setahun === null ? null : pagu - setahun,
    status: lebih(k.realisasi) ? "lewat" : setahun === null ? "belum" : lebih(setahun) ? "kurang" : "cukup",
    habis,
  };
}

/**
 * Isi realisasi alat gaji dari LPJ. LPJ hanya punya satu angka per bulan, jadi THR dan gaji
 * ke-13 yang belum diisi dianggap sudah termasuk di bulannya. Mengembalikan bulan yang terisi.
 */
export function isiRealisasiGaji(isi: IsianGaji, daftar: DaftarKredit): number[] {
  const terisi = new Set<number>();
  const periode = daftarPeriode(isi);
  for (const k of daftar.baris.filter(k => adalahGaji(k.kode))) {
    k.bulan.forEach((nominal, i) => {
      if (nominal === null) return;
      const nyata = (isi.realisasi[k.kode] ??= {});
      const awal = periode.findIndex(p => p.id === String(i + 1));
      let tambahan = 0;
      for (const p of periode.slice(awal + 1)) {
        if (/^\d+$/.test(p.id)) break;
        tambahan += Number((nyata[p.id] ??= "0"));
      }
      nyata[String(i + 1)] = String(Math.max(0, nominal - tambahan));
      terisi.add(i + 1);
    });
  }
  return [...terisi].sort((a, b) => a - b);
}
