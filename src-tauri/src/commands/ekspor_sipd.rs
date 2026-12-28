//! Baca ekspor Excel "RKA-Belanja SKPD" dari SIPD, satu sub kegiatan per berkas.
//! Berkasnya bisa berdiri sendiri, atau terkumpul di ZIP dari "Semua RKA Rincian Excel".
//!
//! Berkas ditolak bila ada satu saja jumlah yang tidak cocok, atau baris yang tidak
//! dikenali, supaya hasil pencocokan tidak pernah didasarkan pada isi yang terpotong.

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};

use calamine::{Data, DataType, Range, Reader, Xlsx};

use super::impor_pagu::baca_rupiah;
use super::impor_rincian::{Item, Kelompok, Keterangan, Rekening, Sub};
use super::import_ssh::baca_nominal;
use super::nomenklatur::rapikan;

#[derive(Debug)]
pub(super) struct Ekspor {
    pub tahun: i64,
    pub uraian: String,
    pub total: f64,
    /// "Alokasi" tahun ini di kepala berkas, yaitu Pagu Validasi di SIPD. Nilainya belum mengikuti
    /// rincian yang diubah sebelum divalidasi, jadi bedanya dengan `total` bukan tanda berkas salah.
    pub pagu_validasi: Option<f64>,
    pub sub: Sub,
}

const BUKAN_RKA: &str = "Bukan ekspor RKA-Belanja sub kegiatan dari SIPD";

// Letak kolom di tabel rincian
const KODE: u32 = 0;
const URAIAN: u32 = 1;
const KOEFISIEN: u32 = 2;
const HARGA: u32 = 4;
const PPN: u32 = 5;
const JUMLAH: u32 = 6;

/// Jauh di atas ukuran ekspor yang wajar, supaya ZIP yang rusak tidak menghabiskan memori.
const UKURAN_MAKS: u64 = 50 * 1024 * 1024;

fn buka(path: &str) -> Result<BufReader<File>, String> {
    File::open(path).map(BufReader::new).map_err(|e| format!("Berkas tidak bisa dibuka: {e}"))
}

fn buka_zip(path: &str) -> Result<zip::ZipArchive<BufReader<File>>, String> {
    zip::ZipArchive::new(buka(path)?).map_err(|e| format!("ZIP tidak bisa dibuka, mungkin unduhannya terputus: {e}"))
}

/// Semua berkas di dalam ZIP, termasuk yang bukan Excel, supaya tidak ada yang terlewat diam-diam.
pub(super) fn isi_zip(path: &str) -> Result<Vec<String>, String> {
    let zip = buka_zip(path)?;
    let mut nama: Vec<String> = zip.file_names()
        // Folder, dan berkas bayangan yang ditambahkan macOS
        .filter(|n| !n.ends_with(['/', '\\']) && !n.starts_with("__MACOSX/"))
        .map(String::from)
        .collect();
    nama.sort();
    if !nama.iter().any(|n| berakhiran(n, "xlsx")) {
        return Err("ZIP ini tidak berisi Excel. Di SIPD, pilih Cetak RKA > Semua RKA Rincian Excel (ZIP)".into());
    }
    Ok(nama)
}

pub(super) fn berakhiran(nama: &str, akhiran: &str) -> bool {
    std::path::Path::new(nama).extension().is_some_and(|a| a.eq_ignore_ascii_case(akhiran))
}

/// Baca satu ekspor. `entri` adalah namanya di dalam ZIP, bila `path` menunjuk ke ZIP.
pub(super) fn baca(path: &str, entri: Option<&str>) -> Result<Ekspor, String> {
    let Some(entri) = entri else { return baca_buku(buka(path)?) };
    if !berakhiran(entri, "xlsx") {
        return Err("Bukan berkas Excel (.xlsx)".into());
    }
    let mut zip = buka_zip(path)?;
    let berkas = zip.by_name(entri).map_err(|e| format!("Berkas di dalam ZIP tidak bisa dibuka: {e}"))?;
    let mut isi = Vec::new();
    berkas.take(UKURAN_MAKS + 1).read_to_end(&mut isi).map_err(|e| format!("Berkas di dalam ZIP rusak: {e}"))?;
    if isi.len() as u64 > UKURAN_MAKS {
        return Err("Berkas terlalu besar untuk ekspor satu sub kegiatan".into());
    }
    baca_buku(Cursor::new(isi))
}

fn baca_buku<R: Read + Seek>(sumber: R) -> Result<Ekspor, String> {
    let mut buku = Xlsx::new(sumber).map_err(|e| format!("Berkas tidak bisa dibuka: {e}"))?;
    let mut lembar: Vec<Range<Data>> =
        buku.worksheets().into_iter().map(|(_, r)| r).filter(|r| !r.is_empty()).collect();
    match lembar.len() {
        1 => baca_lembar(&lembar.remove(0)),
        0 => Err("Berkas kosong".into()),
        n => Err(format!("Berkas berisi {n} lembar, padahal ekspor SIPD hanya satu lembar per sub kegiatan")),
    }
}

/// Jumlah yang tertulis di satu baris judul, dan jumlah item di bawahnya.
struct Judul {
    baris: u32,
    nama: String,
    tertulis: f64,
    hitung: f64,
}

fn baca_lembar(r: &Range<Data>) -> Result<Ekspor, String> {
    let akhir = r.end().map_or(0, |e| e.0);
    let mentah = |b: u32, k: u32| r.get_value((b, k)).map(|c| c.to_string().trim().to_string()).unwrap_or_default();
    let sel = |b: u32, k: u32| rapikan(&mentah(b, k));
    // Nomor baris di pesan mengikuti Excel, yang mulai dari 1
    let nominal = |b: u32, k: u32| {
        r.get_value((b, k)).filter(|c| !c.is_empty()).and_then(baca_nominal)
            .ok_or_else(|| format!("Nominal di baris {} tidak dikenali: \"{}\"", b + 1, sel(b, k)))
    };

    // ── Kepala ──
    let kepala = (0..=akhir).find(|b| sel(*b, KODE) == "Kode Rekening").ok_or(BUKAN_RKA)?;
    let kolom = [
        sel(kepala, URAIAN), sel(kepala, JUMLAH), sel(kepala + 1, KOEFISIEN), sel(kepala + 1, 3),
        sel(kepala + 1, HARGA), sel(kepala + 1, PPN),
    ];
    if kolom != ["Uraian", "Jumlah (Rp)", "Koefisien", "Satuan", "Harga (Rp)", "PPN"] {
        return Err("Susunan kolom rinciannya berbeda dari ekspor RKA-Belanja SIPD yang dikenali".into());
    }
    let tahun = (0..kepala)
        .find_map(|b| sel(b, KODE).split_once("Tahun Anggaran ").and_then(|(_, t)| t.trim().parse::<i64>().ok()))
        .ok_or("Tahun anggaran tidak ditemukan di kepala berkas")?;
    let isian = |label: &str| (0..kepala).find(|b| sel(*b, KODE) == label).map(|b| sel(b, 2));
    let sub_kegiatan = isian("Sub Kegiatan").ok_or(BUKAN_RKA)?;
    let (kode, uraian) = sub_kegiatan.split_once(' ').unwrap_or((&sub_kegiatan, ""));
    if !kode.contains('.') || !kode.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(format!("Kode sub kegiatan tidak dikenali: \"{sub_kegiatan}\""));
    }
    let pagu_validasi = isian(&format!("Alokasi {tahun}")).and_then(|t| baca_rupiah(&t));

    // ── Rincian ──
    let mut sub = Sub { kode: kode.to_string(), rekening: Vec::new() };
    let mut judul_rekening: Vec<(String, Judul)> = Vec::new();
    let mut judul_kelompok: Vec<Judul> = Vec::new();
    let mut judul_keterangan: Vec<Judul> = Vec::new();
    let mut total = None;
    for b in kepala + 2..=akhir {
        let (kode, isi) = (sel(b, KODE), mentah(b, URAIAN));
        let judul = |nama: &str| {
            Ok::<_, String>(Judul { baris: b + 1, nama: nama.to_string(), tertulis: nominal(b, JUMLAH)?, hitung: 0.0 })
        };
        let salah_tempat = || format!("Baris {} tidak berada di bawah rekening dan kelompoknya", b + 1);
        // Baris nomor kolom: 1, 2, 3, ...
        if b == kepala + 2 && kode == "1" && isi == "2" {
            continue;
        }
        if kode == "Jumlah" {
            total = Some(nominal(b, JUMLAH)?);
            break;
        }
        if !kode.is_empty() {
            if !kode.split('.').all(|k| !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit())) {
                return Err(format!("Baris {} tidak dikenali: \"{kode}\"", b + 1));
            }
            judul_rekening.push((kode.clone(), judul(&kode)?));
            sub.rekening.push(Rekening { kode, uraian: rapikan(&isi), kelompok: Vec::new() });
        } else if let Some(nama) = isi.strip_prefix("[ # ]") {
            let (label, dana) = nama.split_once("Sumber Dana :").unwrap_or((nama, ""));
            let rek = sub.rekening.last_mut().ok_or_else(salah_tempat)?;
            rek.kelompok.push(Kelompok {
                // Kelompok berlabel sama di satu rekening tetap terpisah
                nomor: (rek.kelompok.len() + 1).to_string(),
                label: rapikan(label),
                sumber_dana: rapikan(dana),
                keterangan: Vec::new(),
            });
            judul_kelompok.push(judul(&rapikan(label))?);
        } else if let Some(nama) = isi.strip_prefix("[ - ]") {
            let kel = sub.rekening.last_mut().and_then(|r| r.kelompok.last_mut()).ok_or_else(salah_tempat)?;
            kel.keterangan.push(Keterangan {
                nomor: (kel.keterangan.len() + 1).to_string(),
                label: rapikan(nama),
                item: Vec::new(),
            });
            judul_keterangan.push(judul(&rapikan(nama))?);
        } else if !sel(b, KOEFISIEN).is_empty() {
            let ket = sub.rekening.last_mut()
                .and_then(|r| r.kelompok.last_mut())
                .and_then(|k| k.keterangan.last_mut())
                .ok_or_else(salah_tempat)?;
            let (uraian, spesifikasi) = isi.split_once("\nSpesifikasi :").unwrap_or((&isi, ""));
            // Pada gaji, nama item kadang hanya ada di keterangannya
            let uraian = Some(rapikan(uraian)).filter(|u| !u.is_empty()).unwrap_or_else(|| ket.label.clone());
            let jumlah = nominal(b, JUMLAH)?;
            let item = baca_item(
                uraian, rapikan(spesifikasi), &sel(b, KOEFISIEN), nominal(b, HARGA)?, r.get_value((b, PPN)), jumlah,
            ).map_err(|e| format!("Baris {}: {e}", b + 1))?;
            ket.item.push(item);
            judul_kelompok.last_mut().ok_or_else(salah_tempat)?.hitung += jumlah;
            judul_keterangan.last_mut().ok_or_else(salah_tempat)?.hitung += jumlah;
            let rek = &sub.rekening[sub.rekening.len() - 1].kode;
            for (kode, j) in &mut judul_rekening {
                if rek.strip_prefix(kode.as_str()).is_some_and(|sisa| sisa.is_empty() || sisa.starts_with('.')) {
                    j.hitung += jumlah;
                }
            }
        } else if (0..=JUMLAH).any(|k| !sel(b, k).is_empty()) {
            return Err(format!("Baris {} tidak dikenali: \"{}\"", b + 1, rapikan(&isi)));
        }
    }
    let total = total.ok_or("Baris Jumlah di akhir rincian tidak ada, berkasnya mungkin terpotong")?;

    // ── Semua jumlah harus cocok ──
    let judul = judul_rekening.iter().map(|j| &j.1).chain(&judul_kelompok).chain(&judul_keterangan);
    if let Some(j) = judul.into_iter().find(|j| !sama(j.tertulis, j.hitung)) {
        return Err(format!(
            "Baris {} ({}) tertulis {}, tetapi jumlah item di bawahnya {}",
            j.baris, j.nama, rp(j.tertulis), rp(j.hitung)
        ));
    }
    let jumlah_item: f64 = judul_keterangan.iter().map(|j| j.hitung).sum();
    if !sama(total, jumlah_item) {
        return Err(format!("Jumlah di akhir rincian {}, tetapi jumlah semua itemnya {}", rp(total), rp(jumlah_item)));
    }
    // Baris induk (akun sampai rincian objek) hanya membawa jumlah
    sub.rekening.retain(|r| !r.kelompok.is_empty());
    Ok(Ekspor { tahun, uraian: uraian.to_string(), total, pagu_validasi, sub })
}

fn rp(n: f64) -> String {
    format!("Rp{}", super::bandingkan::angka(n))
}

/// SIPD membulatkan ke rupiah.
pub(super) fn sama(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.0
}

fn baca_item(
    uraian: String, spesifikasi: String, koefisien: &str, harga: f64, ppn: Option<&Data>, jumlah: f64,
) -> Result<Item, String> {
    let ppn = match ppn {
        Some(c) if !c.is_empty() => baca_persen(c).ok_or_else(|| format!("PPN tidak dikenali: \"{c}\""))?,
        _ => 0.0,
    };
    let mut item = Item { uraian, spesifikasi, koef: Vec::new(), harga, ppn };
    // Tulisan "1.500" bisa berarti seribu lima ratus atau satu setengah. Yang benar adalah
    // yang hasil kalinya sama dengan jumlah di berkas.
    let cara: [fn(&str) -> Option<f64>; 2] = [baca_rupiah, |s| s.parse().ok()];
    let mut terbaca = false;
    for baca in cara {
        let Some(koef) = baca_koefisien(koefisien, baca) else { continue };
        terbaca = true;
        item.koef = koef;
        if sama(item.total(), jumlah) {
            return Ok(item);
        }
    }
    Err(if terbaca {
        format!("jumlah {} tidak sama dengan {koefisien} x harga {}", rp(jumlah), rp(harga))
    } else {
        format!("koefisien tidak dikenali: \"{koefisien}\"")
    })
}

/// `3 Orang / Hari x 10 Kali` menjadi (3, Orang / Hari) dan (10, Kali), paling banyak empat.
fn baca_koefisien(teks: &str, baca: fn(&str) -> Option<f64>) -> Option<Vec<(f64, String)>> {
    let mut hasil: Vec<(f64, String)> = Vec::new();
    for bagian in teks.split(" x ") {
        let (angka, satuan) = bagian.split_once(' ').unwrap_or((bagian, ""));
        match (baca(angka), hasil.last_mut()) {
            (Some(n), _) => hasil.push((n, satuan.to_string())),
            // " x " yang tidak diikuti angka adalah bagian dari nama satuan
            (None, Some(akhir)) => akhir.1 = format!("{} x {bagian}", akhir.1),
            (None, None) => return None,
        }
    }
    (hasil.len() <= 4).then_some(hasil)
}

fn baca_persen(c: &Data) -> Option<f64> {
    if let Some(n) = c.get_float() {
        // Sel berformat persen menyimpan 11% sebagai 0,11
        return Some(if n > 0.0 && n < 1.0 { n * 100.0 } else { n });
    }
    c.to_string().trim().trim_end_matches('%').trim().replace(',', ".").parse().ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use rust_xlsxwriter::Workbook;

    /// Satu baris tabel: kode, uraian, koefisien, satuan, harga, PPN, jumlah.
    pub type Baris = (&'static str, &'static str, &'static str, f64, &'static str, f64);

    /// Karangan, dengan susunan yang sama seperti ekspor SIPD.
    pub fn contoh() -> Vec<Baris> {
        vec![
            ("5", "BELANJA", "", 0.0, "", 10_775.0),
            ("5.1", "BELANJA OPERASI", "", 0.0, "", 10_775.0),
            ("5.1.01", "Gaji", "", 0.0, "", 4_000.0),
            ("", "[ # ] Gaji\nSumber Dana : Dana Contoh (DC)", "", 0.0, "", 4_000.0),
            ("", "[ - ] Gaji Pokok", "", 0.0, "", 4_000.0),
            ("", "", "1 Tahun", 4_000.0, "0%", 4_000.0),
            ("5.1.02", "ATK", "", 0.0, "", 6_775.0),
            ("", "[ # ] ATK\nSumber Dana : Pajak Contoh", "", 0.0, "", 500.0),
            ("", "[ - ] ATK", "", 0.0, "", 500.0),
            ("", "Kertas\nSpesifikasi : -", "2 Rim", 100.0, "0%", 200.0),
            ("", "Pena\nSpesifikasi : Biru", "3 Kotak", 100.0, "0%", 300.0),
            ("", "[ # ] ATK\nSumber Dana : Pajak Contoh", "", 0.0, "", 6_275.0),
            ("", "[ - ] ATK", "", 0.0, "", 275.0),
            ("", "Pena\nSpesifikasi : Biru", "2,5 Kotak", 100.0, "10%", 275.0),
            ("", "[ - ] Pelatih", "", 0.0, "", 6_000.0),
            ("", "Pelatih\nSpesifikasi : -", "3 Orang / Hari x 10 Kali", 200.0, "0%", 6_000.0),
            ("Jumlah", "", "", 0.0, "", 10_775.0),
        ]
    }

    /// Tulis berkas uji. Tiap tes memakai nama yang berbeda karena berjalan bersamaan.
    pub fn tulis(nama: &str, kode: &str, alokasi: &str, baris: &[Baris]) -> String {
        let mut buku = Workbook::new();
        let ws = buku.add_worksheet();
        let mut teks = |b: u32, k: u16, t: &str| {
            if !t.is_empty() {
                ws.write_string(b, k, t).unwrap();
            }
        };
        teks(1, 0, "Pemerintah Kabupaten Contoh Tahun Anggaran 2030");
        for (i, (label, isi)) in [("Sub Kegiatan", format!("{kode} Sub Contoh")), ("Alokasi 2029", "Rp 1,00".into()),
            ("Alokasi 2030", alokasi.to_string())].iter().enumerate() {
            teks(4 + i as u32, 0, label);
            teks(4 + i as u32, 1, ":");
            teks(4 + i as u32, 2, isi);
        }
        for (b, k, t) in [(9, 0, "Kode Rekening"), (9, 1, "Uraian"), (9, 2, "Rincian Perhitungan"), (9, 6, "Jumlah (Rp)"),
            (10, 2, "Koefisien"), (10, 3, "Satuan"), (10, 4, "Harga (Rp)"), (10, 5, "PPN")] {
            teks(b, k, t);
        }
        (0..7).for_each(|k| teks(11, k, &(k + 1).to_string()));
        for (i, (kode, uraian, koef, harga, ppn, jumlah)) in baris.iter().enumerate() {
            let b = 12 + i as u32;
            for (k, t) in [(0, *kode), (1, *uraian), (2, *koef), (5, *ppn)] {
                if !t.is_empty() {
                    ws.write_string(b, k, t).unwrap();
                }
            }
            if !koef.is_empty() {
                ws.write_number(b, 4, *harga).unwrap();
            }
            ws.write_number(b, 6, *jumlah).unwrap();
        }
        // Daftar penanda tangan di bawah rincian, nomornya mirip kode rekening
        if baris.last().is_some_and(|b| b.0 == "Jumlah") {
            ws.write_string(12 + baris.len() as u32 + 3, 0, "5").unwrap();
        }
        let path = std::env::temp_dir().join(format!("aerarium-ekspor-{}-{nama}.xlsx", std::process::id()));
        buku.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn baca_uji(nama: &str, alokasi: &str, baris: &[Baris]) -> Result<Ekspor, String> {
        let path = tulis(nama, "1.01.01.2.01.0001", alokasi, baris);
        let hasil = baca(&path, None);
        std::fs::remove_file(path).unwrap();
        hasil
    }

    #[test]
    fn ekspor_terbaca_utuh() {
        let e = baca_uji("utuh", "Rp 10.775,00", &contoh()).unwrap();
        assert_eq!((e.tahun, e.sub.kode.as_str(), e.uraian.as_str(), e.total), (2030, "1.01.01.2.01.0001", "Sub Contoh", 10_775.0));
        assert_eq!(e.sub.rekening.iter().map(|r| r.kode.as_str()).collect::<Vec<_>>(), ["5.1.01", "5.1.02"]);
        let gaji = &e.sub.rekening[0].kelompok[0];
        assert_eq!((gaji.sumber_dana.as_str(), gaji.keterangan[0].item[0].uraian.as_str()), ("Dana Contoh (DC)", "Gaji Pokok"));
        let atk = &e.sub.rekening[1].kelompok;
        assert_eq!(atk.len(), 2);
        assert_eq!(atk[0].keterangan[0].item[1].spesifikasi, "Biru");
        assert_eq!((atk[1].keterangan[0].item[0].koef[0].0, atk[1].keterangan[0].item[0].ppn), (2.5, 10.0));
        assert_eq!(atk[1].keterangan[1].item[0].koef, [(3.0, "Orang / Hari".to_string()), (10.0, "Kali".to_string())]);
    }

    #[test]
    fn koefisien_dibaca_sesuai_jumlahnya() {
        let k = |t: &str, harga: f64, jumlah: f64| {
            baca_item("x".into(), String::new(), t, harga, None, jumlah).map(|i| i.koef.iter().map(|k| k.0).collect::<Vec<_>>())
        };
        assert_eq!(k("1.500 Lembar", 2.0, 3000.0).unwrap(), [1500.0]);
        assert_eq!(k("1.500 Lembar", 2.0, 3.0).unwrap(), [1.5]);
        assert_eq!(k("7000 Lembar", 2.0, 14_000.0).unwrap(), [7000.0]);
        assert_eq!(k("2 Rol 3 x lipat x 4 Kali", 1.0, 8.0).unwrap(), [2.0, 4.0]);
        assert!(k("Lembar", 2.0, 2.0).unwrap_err().contains("koefisien"));
    }

    #[test]
    fn berkas_dengan_jumlah_salah_ditolak() {
        let coba = |nama: &str, ubah: &dyn Fn(&mut Vec<Baris>)| {
            let mut b = contoh();
            ubah(&mut b);
            baca_uji(nama, "Rp 10.775,00", &b).unwrap_err()
        };
        // Baris tabel pertama ada di baris 13 Excel
        assert!(coba("item", &|b| b[9].5 = 250.0).contains("Baris 22"));
        assert!(coba("hilang", &|b| { b.remove(9); }).contains("Baris 13"));
        assert!(coba("kelompok", &|b| b[7].5 = 501.0).contains("Baris 20 (ATK)"));
        assert!(coba("keterangan", &|b| b[14].5 = 1.0).contains("Pelatih"));
        assert!(coba("jumlah", &|b| b[16].5 = 1.0).contains("Jumlah di akhir"));
        assert!(coba("potong", &|b| b.truncate(16)).contains("terpotong"));
        assert!(coba("asing", &|b| b[9].2 = "").contains("tidak dikenali"));
    }

    #[test]
    fn pagu_validasi_yang_belum_mengikuti_rincian_tidak_menolak() {
        let e = baca_uji("alokasi", "Rp 10.000,00", &contoh()).unwrap();
        assert_eq!((e.total, e.pagu_validasi), (10_775.0, Some(10_000.0)));
        assert_eq!(baca_uji("alokasi-kosong", "", &contoh()).unwrap().pagu_validasi, None);
    }
}
