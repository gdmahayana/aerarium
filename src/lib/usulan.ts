import { formatRp } from "$lib/format";

export interface KelompokAset { kode: string; uraian: string; jenis: string; kunci_rekening: string; }
export interface Saran { kunci_rekening: string; kode: string; jenis: string; sumber: "shs" | "usulan"; jumlah: number; }
export type Dasar = "" | "survei" | "tarif" | "gelondongan";
export interface KertasKerja {
  dasar: Dasar; tkdn: string; survei: { harga: number | null; sumber: string }[];
  /** Peraturan yang menetapkan tarif, atau alasan harganya gelondongan */
  ketentuan: string;
  cara: "" | "hitungan" | "realisasi" | "penjelasan";
  faktor: { uraian: string; nilai: number | null; persen: boolean }[];
  realisasi: number | null; realisasi_tahun: string; kenaikan: number | null; penjelasan: string;
}
/** Satu harga di SHS resmi, dengan kode kelompok asetnya (kosong bila tidak tercatat). */
export interface HargaResmi {
  id: number; kode: string; harga: number; kelompok: string;
  /** Belum ada saat usulannya diajukan */
  baru: boolean;
}
export interface BarisUsulan {
  /** Penanda tetap baris ini, juga dipakai SHS rencananya */
  unik: string;
  kode: string; uraian: string; spesifikasi: string; satuan: string; harga: number | null;
  rekening: string; rekening2: string; kelompok: string; kertas_kerja: KertasKerja;
  harga_resmi: HargaResmi[];
  /** SHS resmi yang dipilih sendiri sebagai jawaban usulan ini */
  pasangan: { id: number; kode: string; kelompok: string; uraian: string; harga: number } | null;
}
export interface Usulan {
  id: number; nomor: string; judul: string; nama: string; jabatan: string; opd: string; singkatan: string;
  diajukan: boolean; justifikasi: number; inflasi: number; baris: BarisUsulan[];
}
export interface Calon {
  uraian: string; spesifikasi: string; satuan: string; harga: number; rekening: string;
  harga_resmi: HargaResmi[]; sub: string[]; sudah_diusulkan: boolean;
}

/** Satu kode SHS resmi hasil usulan. */
export interface KodeTerbit {
  id: number; usulan_id: number[]; kode: string; uraian: string; spesifikasi: string; satuan: string; harga: number;
  rekening: string[];
  /** Harga yang diusulkan, bila terbitnya berbeda */
  harga_usulan: number | null;
  /** Bidang yang memakainya di rincian */
  bidang: string[];
}

/** Pesan berisi kode SHS untuk ditempel ke WhatsApp. Tanda bintang menjadi huruf tebal di sana. */
export function teksKode(kode: KodeTerbit[], tahun: number, bidang: string): string {
  const item = kode.map((k, i) => [
    `${i + 1}. *${k.uraian.trim()}*${k.spesifikasi.trim() && k.spesifikasi.trim() !== "-" ? ` (${k.spesifikasi.trim()})` : ""}`,
    `Kode SHS: ${k.kode}`,
    `Harga: ${formatRp(k.harga)} / ${k.satuan}`,
    ...(k.rekening.length ? [`Rekening: ${k.rekening.join(", ")}`] : []),
  ].join("\n"));
  return [`Kode SHS ${tahun} yang sudah terbit di SIPD${bidang ? ` untuk ${bidang}` : ""}:`, ...item].join("\n\n");
}

export function barisKosong(): BarisUsulan {
  return {
    unik: `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`,
    kode: "", uraian: "", spesifikasi: "", satuan: "", harga: null, rekening: "", rekening2: "", kelompok: "",
    kertas_kerja: {
      dasar: "", tkdn: "", survei: [1, 2, 3].map(() => ({ harga: null, sumber: "" })), ketentuan: "", cara: "", faktor: [],
      realisasi: null, realisasi_tahun: "", kenaikan: null, penjelasan: "",
    },
    harga_resmi: [], pasangan: null,
  };
}

/** Pisahkan harga SHS resmi yang kelompok asetnya sama dengan usulan dari yang berbeda. */
export function pisahKelompok(kode: string, resmi: HargaResmi[]) {
  const sama = (h: HargaResmi) => !kode.trim() || !h.kelompok || kunciKode(h.kelompok) === kunciKode(kode);
  return { sama: resmi.filter(sama), lain: resmi.filter((h) => !sama(h)) };
}

/**
 * Keadaan satu item terhadap SHS resmi:
 * - "ada": isi, harga, dan kelompoknya sama
 * - "dipilih": dipasangkan sendiri dengan SHS resmi tertentu
 * - "berbeda": baru terbit di kelompok yang sama dengan harga lain
 * - "kelompok": harganya ada, tetapi di kelompok lain
 * - "lama": di SHS resmi masih harga sebelum diajukan
 * - "belum": belum ada
 */
export function statusResmi(b: BarisUsulan): { apa: "ada" | "dipilih" | "berbeda" | "kelompok" | "lama" | "belum"; resmi: HargaResmi[] } {
  if (b.pasangan) return { apa: "dipilih", resmi: [] };
  const seharga = (h: HargaResmi) => b.harga !== null && Math.abs(h.harga - b.harga) < 0.005;
  const { sama, lain } = pisahKelompok(b.kode, b.harga_resmi);
  const pilihan = [
    ["ada", sama.filter(seharga)], ["berbeda", sama.filter((h) => h.baru)],
    ["kelompok", lain.filter((h) => h.baru || seharga(h))], ["lama", sama],
  ] as const;
  const [apa, resmi] = pilihan.find(([, daftar]) => daftar.length > 0) ?? ["belum", []];
  return { apa, resmi };
}

/** Item yang sudah diajukan dan sudah dijawab SHS resmi. */
export const sudahTerbit = (b: BarisUsulan) => ["ada", "dipilih", "berbeda"].includes(statusResmi(b).apa);

export const NAMA_DASAR: Record<Dasar, string> = {
  "": "Belum ditentukan", survei: "Survei 3 penyedia", tarif: "Tarif dari peraturan", gelondongan: "Gelondongan",
};

/**
 * Dugaan dasar harga dari rekeningnya, untuk membantu menjawab pertanyaan. Hanya saran:
 * Perbup Karangasem 18/2025 tidak merinci belanja mana yang boleh gelondongan.
 */
export function saranDasar(b: BarisUsulan): { dasar: Exclude<Dasar, "">; alasan: string } | null {
  const r = kunciKode(b.rekening);
  const diawali = (...kode: string[]) => kode.some((k) => r === k || r.startsWith(k + "."));
  if (diawali("5.1.2.2.2")) return { dasar: "tarif", alasan: "iuran jaminan biasanya memakai tarif dari peraturan" };
  if (diawali("5.1.2.2.1.59", "5.1.2.2.1.60", "5.1.2.2.1.61", "5.1.2.2.1.63")) return { dasar: "gelondongan", alasan: "tagihan bulanan sulit dirinci di muka" };
  if (diawali("5.1.2.1.1.4")) return { dasar: "gelondongan", alasan: "kebutuhan BBM setahun sulit dirinci di muka" };
  if (diawali("5.1.2.4")) return { dasar: "gelondongan", alasan: "perjalanan dinas sulit dirinci di muka" };
  if (diawali("5.2") || b.kelompok === "SSH") return { dasar: "survei", alasan: "barangnya bisa ditanyakan harganya ke penyedia" };
  return null;
}

/** Harga menurut kertas kerja, sebelum dibulatkan. Null bila angkanya tidak dihitung. */
export function hasilKertas(b: BarisUsulan, u: Usulan): number | null {
  const k = b.kertas_kerja;
  if (k.dasar === "survei") {
    const harga = k.survei.flatMap((s) => s.harga ? [s.harga] : []);
    return harga.length ? harga.reduce((a, h) => a + h, 0) / harga.length * u.justifikasi * u.inflasi : null;
  }
  if (k.dasar === "gelondongan" && k.cara === "realisasi") return k.realisasi ? k.realisasi * (1 + (k.kenaikan ?? 0) / 100) : null;
  if (k.dasar === "tarif" || (k.dasar === "gelondongan" && k.cara !== "penjelasan")) {
    const nilai = k.faktor.flatMap((f) => f.nilai === null ? [] : [f.persen ? f.nilai / 100 : f.nilai]);
    return nilai.length ? nilai.reduce((a, n) => a * n, 1) : null;
  }
  return null;
}

/** Hasil survei dibulatkan ke tiga angka pertama (235.392 menjadi 235.000), lainnya ke rupiah. */
export function hargaUsulan(b: BarisUsulan, hasil: number): number {
  if (b.kertas_kerja.dasar !== "survei") return Math.round(hasil);
  const langkah = 10 ** Math.max(0, Math.floor(Math.log10(hasil)) - 2);
  return Math.round(hasil / langkah) * langkah;
}

/** Yang masih kurang di kertas kerja. Kosong berarti lengkap. */
export function kurangKertas(b: BarisUsulan, u: Usulan): string[] {
  const k = b.kertas_kerja, kurang: string[] = [];
  if (!k.dasar) return ["dasar harga belum ditentukan"];
  if (k.dasar === "survei") {
    const n = k.survei.filter((s) => s.harga && s.sumber.trim()).length;
    if (n < 3) kurang.push(`survei baru ${n} dari 3 penyedia`);
  } else {
    if (!k.ketentuan.trim()) kurang.push(k.dasar === "tarif" ? "peraturannya belum ditulis" : "alasannya belum ditulis");
    if (k.dasar === "gelondongan" && k.cara === "penjelasan" ? !k.penjelasan.trim() : hasilKertas(b, u) === null) kurang.push("dasar angkanya belum diisi");
  }
  const hasil = hasilKertas(b, u);
  if (hasil !== null && b.harga && b.harga > Math.max(hasil, hargaUsulan(b, hasil)) + 0.5) kurang.push("harga usulan di atas hasil hitungan");
  return kurang;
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
