/**
 * Hitungan gaji dan TPP per bulan, THR, dan gaji ketiga belas, serta penjagaan kreditnya.
 * Semua isian berupa teks angka dari InputRupiah; teks kosong berarti belum diisi.
 */

const BULAN = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
export const PILIHAN_BULAN = BULAN.map((nama, i) => ({ id: String(i + 1), nama }));

type PerPeriode = Record<string, Record<string, string>>;

export interface IsianGaji {
  versi: 2;
  /** THR dan gaji ketiga belas dalam persen dari sekali bayar */
  thr_gaji: string;
  thr_tpp: string;
  g13_gaji: string;
  g13_tpp: string;
  /** Bulan pembayarannya, "1" sampai "12" */
  thr_bulan: string;
  g13_bulan: string;
  cadangan_gaji: string;
  cadangan_tpp: string;
  tarif_kesehatan: string;
  tarif_kecelakaan: string;
  tarif_kematian: string;
  /** Iuran kesehatan sebulan yang berasal dari TPP */
  kesehatan_tpp_pns: string;
  kesehatan_tpp_pppk: string;
  /** Per kode rekening: jumlah sekali bayar, dan rencana setahun bila ditimpa */
  sekali: Record<string, string>;
  rencana: Record<string, string>;
  /** Per kode rekening lalu periode ("1".."12", "thr", "g13") */
  bulan: PerPeriode;
  realisasi: PerPeriode;
}

export const ISIAN_BAWAAN: IsianGaji = {
  versi: 2,
  thr_gaji: "100", thr_tpp: "100", g13_gaji: "100", g13_tpp: "100", thr_bulan: "3", g13_bulan: "6",
  cadangan_gaji: "2.5", cadangan_tpp: "2.5",
  tarif_kesehatan: "4", tarif_kecelakaan: "0.24", tarif_kematian: "0.72",
  kesehatan_tpp_pns: "", kesehatan_tpp_pppk: "",
  sekali: {}, rencana: {}, bulan: {}, realisasi: {},
};

const angka = (teks: string | undefined) => (teks ? Number(teks) : null);
const persen = (dasar: number, tarif: string) => Math.round((dasar * (angka(tarif) ?? 0)) / 100);

export const adalahTpp = (kode: string) => kode.startsWith("5.1.01.02");
export const adalahIuran = (kode: string) => /^5\.1\.01\.01\.(009|010|011)\./.test(kode);

/** Isian versi pertama memakai jumlah kali bayar, dan PPh-nya diisi sejumlah setahun. */
export function bacaIsian(simpanan: Record<string, unknown> | null): IsianGaji {
  const bawaan = structuredClone(ISIAN_BAWAAN);
  if (!simpanan) return bawaan;
  if (simpanan.versi === 2) return { ...bawaan, ...simpanan };
  const { kali_gaji, kali_tpp, kali_iuran: _, ...lama } = simpanan as Record<string, any>;
  const isi: IsianGaji = { ...bawaan, ...lama };
  const tambahan = (kali: string | undefined, ke: number) => (Number(kali ?? 14) >= 12 + ke ? "100" : "0");
  isi.thr_gaji = tambahan(kali_gaji, 1);
  isi.g13_gaji = tambahan(kali_gaji, 2);
  isi.thr_tpp = tambahan(kali_tpp, 1);
  isi.g13_tpp = tambahan(kali_tpp, 2);
  for (const kode of Object.keys(isi.sekali).filter(k => k.startsWith("5.1.01.01.007"))) {
    const setahun = angka(isi.sekali[kode]);
    if (setahun === null) continue;
    const kali = 12 + Number(isi.thr_gaji) / 100 + Number(isi.g13_gaji) / 100;
    const sekali = Math.floor(setahun / kali);
    isi.sekali[kode] = String(sekali);
    // Sisa pembagian dibayar di Desember supaya jumlah setahunnya tetap
    if (setahun !== sekali * kali) isi.bulan[kode] = { "12": String(setahun - sekali * (kali - 1)) };
  }
  return isi;
}

export interface Periode { id: string; nama: string; }

/** Bulan-bulan menurut urutan bayar, dengan THR dan gaji ketiga belas sesudah bulannya. */
export function daftarPeriode(isi: IsianGaji): Periode[] {
  return PILIHAN_BULAN.flatMap(b => [
    b,
    ...(isi.thr_bulan === b.id ? [{ id: "thr", nama: "THR" }] : []),
    ...(isi.g13_bulan === b.id ? [{ id: "g13", nama: "Gaji ke-13" }] : []),
  ]);
}

/** Bagian dari sekali bayar yang dibayarkan di periode ini, dalam persen */
export function bagianPeriode(kode: string, periode: string, isi: IsianGaji): string {
  if (periode !== "thr" && periode !== "g13") return "100";
  if (adalahIuran(kode)) return "0";
  return isi[`${periode}_${adalahTpp(kode) ? "tpp" : "gaji"}`];
}

/** Hitungan satu periode dari sekali bayar dan tarif, tanpa melihat isian per bulannya */
export function hitunganPeriode(kode: string, periode: string, isi: IsianGaji): number | null {
  const ditulis = angka(isi.sekali[kode]);
  if (ditulis !== null) return persen(ditulis, bagianPeriode(kode, periode, isi));
  if (!adalahIuran(kode)) return null;
  const pegawai = kode.slice(-5);
  const bayar = (kelompok: string) => rencanaPeriode(`5.1.01.01.${kelompok}.${pegawai}`, periode, isi);
  const pokok = bayar("001");
  if (pokok === null) return null;
  if (periode === "thr" || periode === "g13") return 0;
  switch (kode.slice(10, 13)) {
    case "009": {
      const dasar = ["001", "002", "003", "004", "005"].reduce((n, k) => n + (bayar(k) ?? 0), 0);
      return persen(dasar, isi.tarif_kesehatan) + (angka(pegawai === "00001" ? isi.kesehatan_tpp_pns : isi.kesehatan_tpp_pppk) ?? 0);
    }
    case "010": return persen(pokok, isi.tarif_kecelakaan);
    default: return persen(pokok, isi.tarif_kematian);
  }
}

export const rencanaPeriode = (kode: string, periode: string, isi: IsianGaji): number | null =>
  angka(isi.bulan[kode]?.[periode]) ?? hitunganPeriode(kode, periode, isi);

export interface BarisHitungan {
  /** Iuran sebulan dari tarif, dipakai selama tidak diketik sendiri */
  otomatis: number | null;
  /** Jumlah semua periode; null bila belum ada yang terisi */
  kebutuhan: number | null;
  /** Kebutuhan ditambah cadangan, sebelum ditimpa */
  hitungan: number | null;
  /** Yang masuk ke rincian; null berarti rekening ini tidak diubah */
  rencana: number | null;
}

export function hitungGaji(kode: string, isi: IsianGaji): BarisHitungan {
  const nilai = daftarPeriode(isi).map(p => rencanaPeriode(kode, p.id, isi)).filter(n => n !== null);
  const kebutuhan = nilai.length ? nilai.reduce((a, b) => a + b, 0) : null;
  const cadangan = angka(adalahTpp(kode) ? isi.cadangan_tpp : isi.cadangan_gaji) ?? 0;
  let hitungan = kebutuhan;
  if (kebutuhan !== null && cadangan > 0) {
    // Dibulatkan ke atas ke ribuan; sisa pecahan biner tidak boleh menambah seribu
    const penuh = Math.round(kebutuhan * (100 + cadangan)) / 100;
    hitungan = Math.ceil(penuh / 1000) * 1000;
  }
  const otomatis = adalahIuran(kode) && !isi.sekali[kode] ? hitunganPeriode(kode, "1", isi) : null;
  return { otomatis, kebutuhan, hitungan, rencana: angka(isi.rencana[kode]) ?? hitungan };
}

export interface Penjagaan {
  realisasi: number;
  /** Rencana periode yang realisasinya belum diisi */
  sisa_kebutuhan: number;
  /** Pagu dikurangi realisasi dan sisa kebutuhan; minus berarti kurang */
  selisih: number;
  /** Periode pertama yang tidak lagi tertutup pagu */
  habis: string | null;
}

/** Periode tanpa realisasi dianggap masih akan dibayar sebesar rencananya. */
export function jagaKredit(kode: string, pagu: number, isi: IsianGaji): Penjagaan {
  let realisasi = 0, sisa_kebutuhan = 0;
  let habis: string | null = null;
  for (const p of daftarPeriode(isi)) {
    const nyata = angka(isi.realisasi[kode]?.[p.id]);
    if (nyata !== null) realisasi += nyata;
    else sisa_kebutuhan += rencanaPeriode(kode, p.id, isi) ?? 0;
    if (habis === null && realisasi + sisa_kebutuhan > pagu + 0.5) habis = p.nama;
  }
  return { realisasi, sisa_kebutuhan, selisih: pagu - realisasi - sisa_kebutuhan, habis };
}

/** Pakai nominal di bulan ini untuk semua periode sesudahnya, misalnya setelah kenaikan berkala. */
export function teruskan(kode: string, periode: string, isi: IsianGaji) {
  const nominal = angka(isi.bulan[kode]?.[periode]);
  if (nominal === null) return;
  const urutan = daftarPeriode(isi);
  for (const p of urutan.slice(urutan.findIndex(x => x.id === periode) + 1)) {
    isi.bulan[kode][p.id] = String(persen(nominal, bagianPeriode(kode, p.id, isi)));
  }
}
