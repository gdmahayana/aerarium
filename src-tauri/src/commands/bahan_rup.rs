//! Bahan RUP: belanja yang mungkin masuk Rencana Umum Pengadaan, disusun dari isi anggaran
//! yang sudah ada, beserta yang berubah antara dua kondisi. Cara pengadaan, metode, dan
//! jadwal paket tidak dicatat di Aerarium, jadi tetap diisi di SiRUP.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::Connection;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError};
use serde_json::Value;

use super::bandingkan::{self, Sumber};
use super::jalur::{self, NamaJalur};
use super::nama_tahun;
use super::nomenklatur::kunci_kode;

/// Urutannya dipakai untuk mengurutkan baris
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Golongan {
    BarangJasa,
    PerluDipastikan,
    DiLuar,
}

impl Golongan {
    fn nama(self) -> &'static str {
        match self {
            Golongan::BarangJasa => "Barang/jasa",
            Golongan::PerluDipastikan => "Perlu dipastikan",
            Golongan::DiLuar => "Di luar",
        }
    }
}

/// Perkiraan menurut rekening. Belanja yang penggolongannya bisa berbeda antar daerah
/// (honorarium, perjalanan dinas, uang untuk pihak ketiga, hibah, bansos, tanah, belanja
/// tidak terduga) ditandai perlu dipastikan, tidak dibuang.
fn golongan(kode: &str, uraian: &str) -> Golongan {
    let kode = format!("{}.", kunci_kode(kode));
    let nama = uraian.to_lowercase();
    let salah_satu = |awalan: &[&str]| awalan.iter().any(|a| kode.starts_with(a));
    // Pegawai, bunga, subsidi, transfer, iuran jaminan, transaksi keuangan, pajak
    if salah_satu(&["5.1.1.", "5.1.3.", "5.1.4.", "5.4.", "5.1.2.2.2.", "5.1.2.2.1.42.", "5.1.2.2.1.67."])
        || nama.contains("paruh waktu")
    {
        return Golongan::DiLuar;
    }
    if salah_satu(&["5.1.2.4.", "5.1.2.5.", "5.1.5.", "5.1.6.", "5.2.1.", "5.3."]) || nama.contains("honorarium") {
        return Golongan::PerluDipastikan;
    }
    if salah_satu(&["5.1.2.", "5.2."]) { Golongan::BarangJasa } else { Golongan::DiLuar }
}

struct Item {
    golongan: Golongan,
    kode_sub: String,
    sub: String,
    kode_rekening: String,
    rekening: String,
    dana: String,
    uraian: String,
    spesifikasi: String,
    volume: String,
    harga: f64,
    ppn: f64,
    jumlah: f64,
}

#[derive(Debug, PartialEq)]
struct Berubah {
    golongan: Golongan,
    kode_sub: String,
    sub: String,
    rekening: String,
    lama: f64,
    baru: f64,
    perubahan: Vec<String>,
}

fn teks(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

fn anak<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v[k].as_array().into_iter().flatten()
}

/// Semua item yang bisa masuk RUP, urut golongan lalu kode.
fn daftar_item(data: &Value) -> Vec<Item> {
    let mut hasil = Vec::new();
    for sub in anak(data, "sub_kegiatan") {
        for rek in anak(sub, "rekening") {
            let golongan = golongan(&teks(rek, "kode"), &teks(rek, "uraian"));
            if golongan == Golongan::DiLuar {
                continue;
            }
            for kel in anak(rek, "pengelompokan") {
                // Kelompok tanpa sumber dana mengikuti sub kegiatannya
                let dana = [kel, sub].iter().find_map(|n| n["sumber_dana"]["nama"].as_str()).unwrap_or("(belum diisi)");
                for i in anak(kel, "keterangan").flat_map(|k| anak(k, "item")) {
                    let volume: Vec<String> = [("volume", "satuan"), ("koef2", "satuan2"), ("koef3", "satuan3"), ("koef4", "satuan4")]
                        .iter()
                        .filter_map(|(k, s)| Some(format!("{} {}", bandingkan::angka(i[*k].as_f64()?), teks(i, s)).trim().to_string()))
                        .collect();
                    hasil.push(Item {
                        golongan,
                        kode_sub: teks(sub, "kode"),
                        sub: teks(sub, "uraian"),
                        kode_rekening: teks(rek, "kode"),
                        rekening: teks(rek, "uraian"),
                        dana: dana.to_string(),
                        uraian: teks(i, "uraian"),
                        spesifikasi: teks(i, "spesifikasi"),
                        volume: volume.join(" x "),
                        harga: i["harga"].as_f64().unwrap_or(0.0),
                        ppn: i["ppn"].as_f64().unwrap_or(0.0),
                        jumlah: i["total"].as_f64().unwrap_or(0.0),
                    });
                }
            }
        }
    }
    hasil.sort_by(|a, b| (a.golongan, &a.kode_sub, &a.kode_rekening).cmp(&(b.golongan, &b.kode_sub, &b.kode_rekening)));
    hasil
}

/// Realisasi dan tautan SHS bukan isi rencana pengadaan.
fn menyentuh_rencana(perubahan: &str) -> bool {
    !perubahan.starts_with("realisasi ") && !perubahan.starts_with("kode SHS ")
}

/// Perubahan di bawah satu rekening, tiap baris diawali nama simpulnya.
fn kumpulkan(n: &Value, hasil: &mut Vec<String>) {
    let isi: Vec<&str> = anak(n, "perubahan").filter_map(Value::as_str).filter(|p| menyentuh_rencana(p)).collect();
    if n["status"] != "sama" && !isi.is_empty() {
        let tanda = match n["status"].as_str() {
            Some("tambah") => " (baru)",
            Some("hapus") => " (dihapus)",
            _ => "",
        };
        hasil.push(format!("{}{tanda}: {}", teks(n, "label"), isi.join(", ")));
    }
    for a in anak(n, "anak") {
        kumpulkan(a, hasil);
    }
}

/// `tanpa_dana`: sub kegiatan dan rekening yang kelompoknya mengikuti sumber dana sub kegiatan
fn daftar_berubah(sub_kegiatan: &[Value], tanpa_dana: &BTreeSet<(String, String)>) -> Vec<Berubah> {
    let mut hasil = Vec::new();
    for s in sub_kegiatan {
        let kode_sub = teks(s, "kode");
        let dana_sub = anak(s, "perubahan").filter_map(Value::as_str).find(|p| p.starts_with("sumber dana "));
        for rek in anak(s, "anak") {
            let kode = teks(rek, "kode");
            let mut perubahan = Vec::new();
            if let Some(p) = dana_sub.filter(|_| tanpa_dana.contains(&(kode_sub.clone(), kode.clone()))) {
                perubahan.push(p.to_string());
            }
            kumpulkan(rek, &mut perubahan);
            let nilai = |k: &str| rek[k].as_f64().unwrap_or(0.0);
            if perubahan.is_empty() && nilai("selisih").abs() <= 0.5 {
                continue;
            }
            let rekening = teks(rek, "label");
            let nama_sub = teks(s, "label");
            hasil.push(Berubah {
                golongan: golongan(&kode, &rekening),
                sub: nama_sub.strip_prefix(&format!("{kode_sub} \u{2014} ")).unwrap_or("").to_string(),
                kode_sub: kode_sub.clone(),
                rekening,
                lama: nilai("a"),
                baru: nilai("b"),
                perubahan,
            });
        }
    }
    hasil.sort_by(|a, b| (a.golongan, &a.kode_sub, &a.rekening).cmp(&(b.golongan, &b.kode_sub, &b.rekening)));
    hasil
}

/// Sub kegiatan dan rekening yang punya kelompok tanpa sumber dana sendiri
fn ikut_dana_sub(data: &Value) -> BTreeSet<(String, String)> {
    anak(data, "sub_kegiatan")
        .flat_map(|s| anak(s, "rekening").map(move |r| (s, r)))
        .filter(|(_, r)| anak(r, "pengelompokan").any(|k| k["sumber_dana"].is_null()))
        .map(|(s, r)| (teks(s, "kode"), teks(r, "kode")))
        .collect()
}

pub fn ekspor(conn: &Connection, a: Sumber, b: Sumber, output_path: &str) -> Result<(), String> {
    let sisi = bandingkan::sisi_bernama(conn, &b)?;
    let hasil = bandingkan::bandingkan(conn, a, b)?;
    if !hasil.sampai_item {
        return Err("Salah satu kondisi hanya menyimpan total per sub kegiatan, jadi Bahan RUP tidak bisa disusun".into());
    }
    let tahun = nama_tahun::dari_anggaran(conn, sisi.anggaran_id).map_err(|e| e.to_string())?;
    let jalur = jalur::baca(conn, tahun)?;
    let berubah = daftar_berubah(&hasil.sub_kegiatan, &ikut_dana_sub(&sisi.data));
    buku(&hasil.label_a, &hasil.label_b, &jalur, &daftar_item(&sisi.data), &berubah, hasil.dianggap.len())
        .and_then(|mut buku| buku.save(output_path))
        .map_err(|e| e.to_string())
}

enum Sel {
    Teks(String),
    Rupiah(f64),
    Selisih(f64),
    Angka(f64),
}

const BARIS_KEPALA: u32 = 4;

fn tulis(
    lembar: &mut Worksheet, judul: &str, keterangan: [String; 2], kolom: &[(&str, f64)], baris: &[Vec<Sel>], jumlah: &[u16],
) -> Result<(), XlsxError> {
    let dasar = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top);
    let kepala = Format::new().set_bold().set_background_color(Color::RGB(0x1e3a5f)).set_font_color(Color::White)
        .set_border(FormatBorder::Thin).set_text_wrap();
    let teks = dasar.clone().set_text_wrap();
    let rupiah = dasar.clone().set_num_format("#,##0");
    let selisih = dasar.clone().set_num_format("+#,##0;-#,##0;0");
    let angka = dasar.clone().set_num_format("#,##0.##");

    lembar.write_with_format(0, 0, judul, &Format::new().set_bold().set_font_size(13))?;
    for (i, k) in keterangan.iter().enumerate() {
        lembar.write(i as u32 + 1, 0, k.as_str())?;
    }
    for (i, (nama, lebar)) in kolom.iter().enumerate() {
        lembar.write_with_format(BARIS_KEPALA, i as u16, *nama, &kepala)?;
        lembar.set_column_width(i as u16, *lebar)?;
    }
    lembar.set_freeze_panes(BARIS_KEPALA + 1, 0)?;
    lembar.set_landscape().set_print_fit_to_pages(1, 0).set_repeat_rows(BARIS_KEPALA, BARIS_KEPALA)?;
    let awal = BARIS_KEPALA + 1;
    for (i, sel) in baris.iter().enumerate() {
        for (j, s) in sel.iter().enumerate() {
            let (r, c) = (awal + i as u32, j as u16);
            match s {
                Sel::Teks(t) => lembar.write_with_format(r, c, t.as_str(), &teks)?,
                Sel::Rupiah(n) => lembar.write_with_format(r, c, n.round(), &rupiah)?,
                Sel::Selisih(n) => lembar.write_with_format(r, c, n.round(), &selisih)?,
                Sel::Angka(n) => lembar.write_with_format(r, c, *n, &angka)?,
            };
        }
    }
    if baris.is_empty() {
        lembar.write(awal, 0, "Tidak ada")?;
        return Ok(());
    }
    let akhir = awal + baris.len() as u32 - 1;
    lembar.autofilter(BARIS_KEPALA, 0, akhir, kolom.len() as u16 - 1)?;
    lembar.write_with_format(akhir + 1, 0, "Total", &teks.clone().set_bold())?;
    for &c in jumlah {
        let nilai: f64 = baris.iter().map(|b| match b[c as usize] {
            Sel::Rupiah(n) | Sel::Selisih(n) => n.round(),
            Sel::Angka(n) => n,
            Sel::Teks(_) => 0.0,
        }).sum();
        let huruf = (b'A' + c as u8) as char;
        // 109 mengikuti penyaringan golongan di Excel
        let rumus = Formula::new(format!("=SUBTOTAL(109,{huruf}{}:{huruf}{})", awal + 1, akhir + 1)).set_result(nilai.to_string());
        let bentuk = if matches!(baris[0][c as usize], Sel::Selisih(_)) { &selisih } else { &rupiah };
        lembar.write_formula_with_format(akhir + 1, c, rumus, &bentuk.clone().set_bold())?;
    }
    Ok(())
}

fn buku(
    label_a: &str, label_b: &str, jalur: &NamaJalur, item: &[Item], berubah: &[Berubah], dianggap: usize,
) -> Result<Workbook, XlsxError> {
    let t = |s: &str| Sel::Teks(s.to_string());
    let awal = |golongan: Golongan, kode: &str, sub: &str| {
        let kepala = jalur.kepala(kode, None);
        let nama = |program: bool| kepala.iter().find(|k| k.program == program).map(|k| format!("{} {}", k.kode, k.nama)).unwrap_or_default();
        vec![t(golongan.nama()), Sel::Teks(nama(true)), Sel::Teks(nama(false)), t(kode), t(sub)]
    };
    const AWAL: [(&str, f64); 5] =
        [("Golongan", 17.0), ("Program", 30.0), ("Kegiatan", 30.0), ("Kode sub kegiatan", 19.0), ("Sub kegiatan", 40.0)];
    let kolom = |lain: &[(&'static str, f64)]| [&AWAL[..], lain].concat();
    let catatan = "Golongan adalah perkiraan menurut rekening. Pastikan yang perlu dipastikan ke bagian pengadaan.";
    let keterangan = || [format!("Isi anggaran: {label_b}"), catatan.to_string()];

    let mut per_rekening: BTreeMap<_, (usize, f64)> = BTreeMap::new();
    for i in item {
        let n = per_rekening
            .entry((i.golongan, &i.kode_sub, &i.kode_rekening, &i.dana, &i.sub, &i.rekening))
            .or_default();
        n.0 += 1;
        n.1 += i.jumlah;
    }
    let mut buku = Workbook::new();
    let baris: Vec<_> = per_rekening.into_iter().map(|((g, kode_sub, kode, dana, sub, rek), (n, total))| {
        let mut b = awal(g, kode_sub, sub);
        b.extend([t(kode), t(rek), t(dana), Sel::Angka(n as f64), Sel::Rupiah(total)]);
        b
    }).collect();
    tulis(buku.add_worksheet().set_name("Per rekening")?, "Bahan RUP per sub kegiatan dan rekening", keterangan(),
        &kolom(&[("Kode rekening", 21.0), ("Rekening", 42.0), ("Sumber dana", 26.0), ("Jumlah item", 10.0), ("Jumlah (Rp)", 18.0)]),
        &baris, &[8, 9])?;

    let baris: Vec<_> = item.iter().map(|i| {
        let mut b = awal(i.golongan, &i.kode_sub, &i.sub);
        b.extend([t(&i.kode_rekening), t(&i.rekening), t(&i.dana), t(&i.uraian), t(&i.spesifikasi), t(&i.volume),
            Sel::Rupiah(i.harga), Sel::Angka(i.ppn), Sel::Rupiah(i.jumlah)]);
        b
    }).collect();
    tulis(buku.add_worksheet().set_name("Per item")?, "Bahan RUP per item", keterangan(),
        &kolom(&[("Kode rekening", 21.0), ("Rekening", 36.0), ("Sumber dana", 26.0), ("Uraian", 38.0), ("Spesifikasi", 38.0),
            ("Volume", 24.0), ("Harga (Rp)", 15.0), ("PPN (%)", 8.0), ("Jumlah (Rp)", 18.0)]),
        &baris, &[13])?;

    let baris: Vec<_> = berubah.iter().map(|u| {
        let mut b = awal(u.golongan, &u.kode_sub, &u.sub);
        b.extend([t(&u.rekening), Sel::Rupiah(u.lama), Sel::Rupiah(u.baru), Sel::Selisih(u.baru - u.lama), Sel::Teks(u.perubahan.join("\n"))]);
        b
    }).collect();
    let anggap = match dianggap {
        0 => catatan.to_string(),
        n => format!("{n} perbedaan kecil yang sudah dianggap sama tidak ditampilkan. {catatan}"),
    };
    tulis(buku.add_worksheet().set_name("Yang berubah")?, "Yang berubah di antara dua kondisi",
        [format!("Dari: {label_a}. Ke: {label_b}"), anggap],
        &kolom(&[("Rekening", 44.0), ("Lama (Rp)", 18.0), ("Baru (Rp)", 18.0), ("Selisih (Rp)", 18.0), ("Yang berubah", 70.0)]),
        &baris, &[6, 7, 8])?;
    Ok(buku)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::ruang_kerja;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2030, 1);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'A', 'Dana A'), (2, 1, 'B', 'Dana B');
             INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.99.01', 'Penunjang');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '2.99.01.2.01', 'Umum');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, '2.99.01.2.01.0001', 'Sub Contoh');
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id) VALUES (1, 1, 1, 1000, 1);
             INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '5.1.02.01.001.00024', 'Alat Tulis Kantor', 6),
                (902, '5.1.02.02.001.00003', 'Honorarium Narasumber', 6), (903, '5.1.01.01.001.00001', 'Gaji Pokok', 6);
             INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901), (2, 1, 902), (3, 1, 903);
             INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, sumber_dana_id) VALUES (1, 1, 'ATK', NULL), (2, 2, 'Honor', 2), (3, 3, 'Gaji', 2);
             INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'k'), (2, 2, 'k'), (3, 3, 'k');
             INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, volume, satuan, koef2, satuan2, harga, ppn) VALUES
                (1, 1, 'Pena', 10, 'Buah', 2, 'Kali', 100, 10), (2, 2, 'Narasumber', 1, 'OJ', NULL, NULL, 500, 0), (3, 3, 'Gaji', 1, 'Tahun', NULL, NULL, 900, 0);",
        ).unwrap();
        conn
    }

    fn berubah(conn: &Connection, rekam: i64) -> Vec<Berubah> {
        let kini = Sumber::Sekarang { anggaran_id: 1 };
        let sisi = bandingkan::sisi_bernama(conn, &kini).unwrap();
        let h = bandingkan::bandingkan(conn, Sumber::Rekam { id: rekam }, kini).unwrap();
        daftar_berubah(&h.sub_kegiatan, &ikut_dana_sub(&sisi.data))
    }

    #[test]
    fn golongan_menurut_rekening() {
        use Golongan::*;
        for (kode, uraian, harap) in [
            ("5.1.02.01.001.00024", "Alat Tulis Kantor", BarangJasa),
            ("5.2.02.10.001.00002", "Personal Computer", BarangJasa),
            ("5.1.02.02.001.00061", "Belanja Tagihan Listrik", BarangJasa),
            ("5.1.02.02.004.00118", "Belanja Sewa Mebel", BarangJasa),
            ("5.1.02.02.001.00081", "Belanja Honorarium Pengadaan Barang/Jasa", PerluDipastikan),
            ("5.1.02.04.001.00001", "Belanja Perjalanan Dinas Biasa", PerluDipastikan),
            ("5.1.05.01.001.00001", "Hibah", PerluDipastikan),
            ("5.1.02.02.002.00001", "Iuran", DiLuar),
            ("5.1.02.02.001.00088", "Belanja jasa PPPK Paruh Waktu", DiLuar),
            ("5.1.01.01.001.00001", "Gaji", DiLuar),
            ("5.4.01", "Bagi Hasil", DiLuar),
        ] {
            assert_eq!(golongan(kode, uraian), harap, "{kode}");
        }
    }

    #[test]
    fn item_memuat_dana_volume_dan_jumlah_tanpa_gaji() {
        let conn = db();
        let sisi = bandingkan::sisi_bernama(&conn, &Sumber::Sekarang { anggaran_id: 1 }).unwrap();
        let item = daftar_item(&sisi.data);
        let isi: Vec<_> = item.iter().map(|i| (i.golongan.nama(), i.uraian.as_str(), i.dana.as_str(), i.volume.as_str(), i.jumlah.round())).collect();
        assert_eq!(isi, [
            ("Barang/jasa", "Pena", "Dana A", "10 Buah x 2 Kali", 2200.0),
            ("Perlu dipastikan", "Narasumber", "Dana B", "1 OJ", 500.0),
        ]);
    }

    #[test]
    fn yang_berubah_mengabaikan_realisasi() {
        let conn = db();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();
        conn.execute("UPDATE rincian_item SET realisasi = 50 WHERE id = 1", []).unwrap();
        assert_eq!(berubah(&conn, id), []);

        conn.execute_batch(
            "UPDATE rincian_item SET harga = 200 WHERE id = 1; UPDATE rincian_item SET harga = 950 WHERE id = 3;",
        ).unwrap();
        let u = berubah(&conn, id);
        assert_eq!(u.iter().map(|u| (u.golongan, u.lama.round(), u.baru.round())).collect::<Vec<_>>(),
            [(Golongan::BarangJasa, 2200.0, 4400.0), (Golongan::DiLuar, 900.0, 950.0)]);
        assert_eq!((u[0].sub.as_str(), &u[0].perubahan), ("Sub Contoh", &vec!["Pena: harga 100 → 200".to_string()]));
    }

    #[test]
    fn ganti_dana_sub_kegiatan_hanya_mengenai_kelompok_yang_mengikutinya() {
        let conn = db();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();
        conn.execute("UPDATE anggaran_sub_kegiatan SET sumber_dana_id = 2", []).unwrap();
        let u = berubah(&conn, id);
        assert_eq!(u.len(), 1);
        assert_eq!((u[0].golongan, &u[0].perubahan), (Golongan::BarangJasa, &vec!["sumber dana Dana A → Dana B".to_string()]));
    }

    #[test]
    fn berkas_bisa_dibaca_kembali() {
        use calamine::{open_workbook, Data, Reader, Xlsx};
        let conn = db();
        let id = ruang_kerja::rekam(&conn, 1, Some("awal".into())).unwrap();
        conn.execute("DELETE FROM rincian_item WHERE id = 2", []).unwrap();
        let path = std::env::temp_dir().join(format!("bahan-rup-{}.xlsx", std::process::id()));
        ekspor(&conn, Sumber::Rekam { id }, Sumber::Sekarang { anggaran_id: 1 }, path.to_str().unwrap()).unwrap();
        let mut buku: Xlsx<_> = open_workbook(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(buku.sheet_names(), ["Per rekening", "Per item", "Yang berubah"]);
        let mut baris = |nama: &str| buku.worksheet_range(nama).unwrap().rows().map(<[Data]>::to_vec).collect::<Vec<_>>();
        let rek = baris("Per rekening");
        assert_eq!(rek[5][1].to_string(), "2.99.01 Penunjang");
        assert_eq!((rek[6][0].to_string(), rek[6][9].to_string()), ("Total".into(), "2200".into()));
        let ubah = baris("Yang berubah");
        assert_eq!((ubah[5][0].to_string(), ubah[5][8].to_string()), ("Perlu dipastikan".into(), "-500".into()));
        assert!(ubah[5][9].to_string().starts_with("Narasumber (dihapus): "), "{}", ubah[5][9]);
    }
}
