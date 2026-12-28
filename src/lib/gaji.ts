/**
 * Hitungan gaji dan TPP per bulan, THR, dan gaji ketiga belas, serta penjagaan kreditnya.
 * Semua isian berupa teks angka dari InputRupiah; teks kosong berarti belum diisi.
 */

const BULAN = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
export const PILIHAN_BULAN = BULAN.map((nama, i) => ({ id: String(i + 1), nama }));

/**
 * Idul Fitri per tahun. 2026 dan 2027 dari SKB libur nasional; sesudahnya perkiraan kalender
 * Umm al-Qura yang bisa bergeser sehari dari penetapan pemerintah. Tahun 2033 punya dua
 * Idul Fitri, dan yang dipakai yang pertama.
 */
const IDUL_FITRI: Record<number, string> = {
  2026: "2026-03-21", 2027: "2027-03-10", 2028: "2028-02-26", 2029: "2029-02-14", 2030: "2030-02-04",
  2031: "2031-01-24", 2032: "2032-01-14", 2033: "2033-01-03", 2034: "2034-12-12", 2035: "2035-12-01",
};
const TAHUN_RESMI = 2027;

/**
 * Usulan bulan THR: bulan dari hari paling cepat THR boleh dibayar, yaitu 10 hari kerja sebelum
 * Idul Fitri (PP 9/2026 pasal 14). Libur lain tidak dihitung, jadi tanggalnya perkiraan.
 */
export function usulanThr(tahun: number): { bulan: string; idul_fitri: Date; perkiraan: boolean } | null {
  if (!IDUL_FITRI[tahun]) return null;
  const idul_fitri = new Date(`${IDUL_FITRI[tahun]}T00:00:00`);
  const hari = new Date(idul_fitri);
  for (let sisa = 10; sisa > 0;) {
    hari.setDate(hari.getDate() - 1);
    if (hari.getDay() % 6 !== 0) sisa--;
  }
  // THR tahun ini memakai anggaran tahun ini, jadi tidak mundur ke Desember
  const bulan = hari.getFullYear() < tahun ? 1 : hari.getMonth() + 1;
  return { bulan: String(bulan), idul_fitri, perkiraan: tahun > TAHUN_RESMI };
}

type PerPeriode = Record<string, Record<string, string>>;

export interface IsianGaji {
  versi: 3;
  /** Tahun anggarannya, untuk mengusulkan bulan THR */
  tahun: number;
  /** THR dan gaji ketiga belas dalam persen dari sekali bayar */
  thr_gaji: string;
  thr_tpp: string;
  g13_gaji: string;
  g13_tpp: string;
  /** Bulan pembayarannya, "1" sampai "12". THR juga bisa "auto", mengikuti Idul Fitri. */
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
  versi: 3, tahun: 0,
  thr_gaji: "100", thr_tpp: "100", g13_gaji: "100", g13_tpp: "100", thr_bulan: "auto", g13_bulan: "6",
  cadangan_gaji: "2.5", cadangan_tpp: "2.5",
  tarif_kesehatan: "4", tarif_kecelakaan: "0.24", tarif_kematian: "0.72",
  kesehatan_tpp_pns: "", kesehatan_tpp_pppk: "",
  sekali: {}, rencana: {}, bulan: {}, realisasi: {},
};

const angka = (teks: string | undefined) => (teks ? Number(teks) : null);
const persen = (dasar: number, tarif: string) => Math.round((dasar * (angka(tarif) ?? 0)) / 100);

export const adalahTpp = (kode: string) => kode.startsWith("5.1.01.02");
export const adalahIuran = (kode: string) => /^5\.1\.01\.01\.(009|010|011)\./.test(kode);

/**
 * Versi 1 memakai jumlah kali bayar, dan PPh-nya diisi sejumlah setahun. Versi 2 selalu mulai
 * dari THR di bulan Maret, jadi Maret di sana dianggap belum dipilih.
 */
export function bacaIsian(simpanan: Record<string, unknown> | null, tahun: number): IsianGaji {
  const bawaan = { ...structuredClone(ISIAN_BAWAAN), tahun };
  if (!simpanan) return bawaan;
  if (simpanan.versi === 3) return { ...bawaan, ...simpanan, tahun };
  if (simpanan.versi === 2) {
    return { ...bawaan, ...simpanan, versi: 3, tahun, thr_bulan: simpanan.thr_bulan === "3" ? "auto" : String(simpanan.thr_bulan) };
  }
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

/** Bulan THR yang berlaku. Tahun di luar daftar Idul Fitri memakai Maret sampai dipilih sendiri. */
export const bulanThr = (isi: IsianGaji) =>
  isi.thr_bulan === "auto" ? usulanThr(isi.tahun)?.bulan ?? "3" : isi.thr_bulan;

/** Bulan-bulan menurut urutan bayar, dengan THR dan gaji ketiga belas sesudah bulannya. */
export function daftarPeriode(isi: IsianGaji): Periode[] {
  const thr = bulanThr(isi);
  return PILIHAN_BULAN.flatMap(b => [
    b,
    ...(thr === b.id ? [{ id: "thr", nama: "THR" }] : []),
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

/** Ikut menentukan rencana atau penjagaan kredit, walaupun rekeningnya tidak ada di rincian */
export function adaIsian(kode: string, isi: IsianGaji): boolean {
  const { kebutuhan, rencana } = hitungGaji(kode, isi);
  return !!kebutuhan || !!rencana || Object.values(isi.realisasi[kode] ?? {}).some(n => Number(n) > 0);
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

/** Jumlah bayar yang biasa ditanyakan TAPD */
export const SKENARIO = [
  { id: "11", label: "11 bulan", bulan: 11, tambahan: false },
  { id: "12", label: "12 bulan", bulan: 12, tambahan: false },
  { id: "14", label: "14 kali bayar", bulan: 12, tambahan: true },
] as const;

export interface Kecukupan {
  judul: string;
  pagu: number;
  /** Rencana bulan Januari */
  sebulan: number;
  /** Berapa kali bayar yang tertutup pagu, dari berapa kali yang direncanakan */
  kali: number;
  rencana_kali: number;
  /** Periode terakhir yang tertutup pagu, dan periode pertama yang tidak */
  sampai: string | null;
  habis: string | null;
  /** Kebutuhan dikurangi pagu, urut seperti SKENARIO; minus berarti pagunya lebih */
  tambahan: number[];
  /** Rekening berpagu tanpa rencana. Pagunya tidak ikut, karena kebutuhannya tidak diketahui. */
  tanpa_rencana: number;
}

/**
 * Pagu cukup untuk berapa kali bayar, per TPP dan gaji, PNS dan PPPK. Pagu satu kelompok
 * digabung, karena antar rekeningnya bisa digeser. Cadangan tidak dihitung sebagai kebutuhan.
 */
export function hitungKecukupan(baris: { kode: string; pagu: number }[], isi: IsianGaji): Kecukupan[] {
  // THR atau gaji ke-13 yang disetel 0% tetap perlu nilainya untuk skenario 14 kali bayar
  const penuh = { ...isi };
  for (const k of ["thr_gaji", "thr_tpp", "g13_gaji", "g13_tpp"] as const) if (!angka(isi[k])) penuh[k] = "100";
  const periode = daftarPeriode(isi);

  return [true, false].flatMap(tpp => ["00001", "00002"].flatMap(pegawai => {
    const semua = baris.filter(b => adalahTpp(b.kode) === tpp && b.kode.endsWith(pegawai));
    const dihitung = semua.filter(b => hitungGaji(b.kode, isi).kebutuhan !== null);
    if (!dihitung.length) return [];
    const nyata = (kode: string, id: string) => angka(isi.realisasi[kode]?.[id]);
    const biaya = (id: string, dari: IsianGaji) =>
      dihitung.reduce((n, b) => n + (nyata(b.kode, id) ?? rencanaPeriode(b.kode, id, dari) ?? 0), 0);
    const pagu = dihitung.reduce((n, b) => n + b.pagu, 0);

    let terpakai = 0, kali = 0, rencana_kali = 0;
    let sampai: string | null = null, habis: string | null = null;
    for (const p of periode) {
      const n = biaya(p.id, isi);
      terpakai += n;
      if (n > 0) rencana_kali++;
      if (habis === null && terpakai > pagu + 0.5) habis = p.nama;
      if (habis === null && n > 0) { kali++; sampai = p.nama; }
    }
    // Yang sudah dibayar selalu dihitung, walaupun di luar skenarionya
    const tambahan = SKENARIO.map(s => periode
      .filter(p => (/^\d+$/.test(p.id) ? Number(p.id) <= s.bulan : s.tambahan) || dihitung.some(b => nyata(b.kode, p.id) !== null))
      .reduce((n, p) => n + biaya(p.id, penuh), 0) - pagu);
    return [{
      judul: `${tpp ? "TPP" : "Gaji"} ${pegawai === "00001" ? "PNS" : "PPPK"}`, pagu, kali, rencana_kali, sampai, habis, tambahan,
      sebulan: dihitung.reduce((n, b) => n + (rencanaPeriode(b.kode, "1", isi) ?? 0), 0),
      tanpa_rencana: semua.filter(b => b.pagu > 0 && !dihitung.includes(b)).length,
    }];
  }));
}

/** Satu kalimat untuk kelompok yang pagunya tidak cukup setahun */
export const peringatanKecukupan = (k: Kecukupan) =>
  k.kali ? `${k.judul} hanya cukup ${k.kali} dari ${k.rencana_kali} kali bayar, kurang mulai ${k.habis}.` : `Pagu ${k.judul} belum cukup untuk sekali bayar.`;

/** Pakai nominal di bulan ini untuk semua periode sesudahnya, misalnya setelah kenaikan berkala. */
export function teruskan(kode: string, periode: string, isi: IsianGaji) {
  const nominal = angka(isi.bulan[kode]?.[periode]);
  if (nominal === null) return;
  const urutan = daftarPeriode(isi);
  for (const p of urutan.slice(urutan.findIndex(x => x.id === periode) + 1)) {
    isi.bulan[kode][p.id] = String(persen(nominal, bagianPeriode(kode, p.id, isi)));
  }
}

/** Rencana 12 bulan untuk anggaran kas; THR dan gaji ketiga belas masuk ke bulan dibayarnya. */
export function rencanaKas(kode: string, isi: IsianGaji): number[] {
  const bulan = PILIHAN_BULAN.map(b => rencanaPeriode(kode, b.id, isi) ?? 0);
  bulan[Number(bulanThr(isi)) - 1] += rencanaPeriode(kode, "thr", isi) ?? 0;
  bulan[Number(isi.g13_bulan) - 1] += rencanaPeriode(kode, "g13", isi) ?? 0;
  return bulan;
}
