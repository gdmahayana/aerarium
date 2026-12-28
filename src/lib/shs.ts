export interface Shs {
  id: number;
  jenis: string;
  sumber: string;
  kode: string;
  uraian: string;
  spesifikasi: string | null;
  satuan: string;
  harga: number;
  kode_rekening: string | null;
}

/** Kode SHS untuk pencarian di SIPD. */
export interface KodeShs {
  kode: string;
  kode_kelompok: string | null;
  uraian_kelompok: string | null;
  id_sipd: string | null;
  resmi: boolean;
  /** Kode SHS resmi lain yang isi dan harganya sama */
  kode_lain: string[];
}

/** SHS yang sedang dipakai sebuah item. */
export type ShsDipakai = Pick<Shs, "id" | "sumber" | "kode" | "uraian" | "satuan" | "harga">;

interface IsianItem {
  uraian: string; spesifikasi: string; harga: string;
  satuan: string; satuan2: string; satuan3: string; satuan4: string;
}

const rapat = (s: string) => s.replace(/\s+/g, "").toLowerCase();

/**
 * Isi item menurut SHS yang dipilih. Semua angka volume tetap. Yang diganti hanya satuan
 * milik SHS sebelumnya, sehingga "2 Kali × 5 Orang / Hari" tidak kehilangan "Kali".
 * Mengembalikan isian yang tertimpa, supaya bisa diberitahukan.
 */
export function isiDariShs(isian: IsianItem, baru: Shs, lama: ShsDipakai | null) {
  const awal = { ...isian };
  isian.uraian = baru.uraian;
  isian.spesifikasi = baru.spesifikasi ?? "";
  isian.harga = String(baru.harga);
  const kolom = ["satuan", "satuan2", "satuan3", "satuan4"] as const;
  const posisi = (satuan: string) => kolom.find((k) => isian[k] && rapat(isian[k]) === rapat(satuan));
  if (!posisi(baru.satuan)) isian[(lama && posisi(lama.satuan)) || "satuan"] = baru.satuan;
  const nama = { uraian: "komponen", spesifikasi: "spesifikasi", harga: "harga", satuan: "satuan", satuan2: "satuan 2", satuan3: "satuan 3", satuan4: "satuan 4" };
  return (Object.keys(nama) as (keyof typeof nama)[])
    .filter((k) => awal[k] && rapat(awal[k]) !== rapat(isian[k]))
    .map((k) => `${nama[k]} "${awal[k]}" menjadi "${isian[k] || "(kosong)"}"`);
}
