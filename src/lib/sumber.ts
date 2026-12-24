import { invoke } from "@tauri-apps/api/core";
import { formatWaktu } from "$lib/format";
import type { RuangKerja } from "$lib/stores/ruang-kerja";
import type { Penetapan } from "$lib/tag";

export interface PilihanSumber {
  kunci: string;
  label: string;
  sumber: Record<string, unknown>;
}

/** Semua kondisi anggaran tahun aktif yang berisi sampai item. Null bila belum ada tahun aktif. */
export async function muatPilihanSumber() {
  const aktif = (await invoke<{ id: number; tahun: number; aktif: boolean }[]>("get_tahun_anggaran")).find(t => t.aktif);
  if (!aktif) return null;
  const { id } = await invoke<{ id: number }>("get_anggaran", { tahunAnggaranId: aktif.id });
  const [penetapan, ruang] = await Promise.all([
    invoke<Penetapan[]>("get_penetapan", { anggaranId: id }),
    invoke<RuangKerja>("get_ruang_kerja", { anggaranId: id }),
  ]);
  const uji = ruang.uji_coba.find(u => u.id === ruang.uji_coba_aktif_id);
  const pilihan: PilihanSumber[] = [{
    kunci: "sekarang",
    label: uji ? `Sekarang: uji coba ${uji.nama}` : "Sekarang: anggaran utama",
    sumber: { jenis: "sekarang", anggaran_id: id },
  }];
  if (uji) pilihan.push({ kunci: "utama", label: "Anggaran utama", sumber: { jenis: "utama", anggaran_id: id } });
  for (const u of ruang.uji_coba.filter(u => u.id !== uji?.id))
    pilihan.push({ kunci: `u${u.id}`, label: `Uji coba: ${u.nama}`, sumber: { jenis: "uji_coba", id: u.id } });
  for (const p of [...penetapan].reverse().filter(p => p.sampai_item))
    pilihan.push({ kunci: `p${p.id}`, label: `Tag ${p.nama}${p.nomor ? " " + p.nomor : ""}`, sumber: { jenis: "penetapan", id: p.id } });
  for (const r of ruang.rekam.filter(r => !penetapan.some(p => p.rekam_id === r.id)))
    pilihan.push({ kunci: `r${r.id}`, label: `Rekam: ${r.pesan ?? "(tanpa pesan)"} — ${formatWaktu(r.created_at)}`, sumber: { jenis: "rekam", id: r.id } });
  return { anggaranId: id, tahun: aktif.tahun, pilihan };
}
