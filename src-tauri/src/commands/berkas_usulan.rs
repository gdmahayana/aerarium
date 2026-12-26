//! Berkas Excel usulan SHS: lembar SHS menurut format usulan DPMD, lembar Kertas Kerja
//! berisi survei harga, dan lembar Dasar Harga untuk tarif dan gelondongan.

use std::collections::HashMap;

use calamine::{open_workbook_auto, Data, Range, Reader};
use rusqlite::Connection;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError};

use super::usulan_shs::{baca, buat, simpan_dalam, Baris, KertasKerja, Survei, Usulan, JENIS, JUMLAH_SURVEI};

const FORMAT_HARGA: &str = r#"_-* #,##0_-;\-* #,##0_-;_-* "-"_-;_-@_-"#;
const FORMAT_HARGA_DESIMAL: &str = r#"_-* #,##0.00_-;\-* #,##0.00_-;_-* "-"_-;_-@_-"#;
const TINGGI: f64 = 31.9;

/// Kolom huruf A, B, ... untuk rumus.
fn huruf_kolom(k: u16) -> char {
    (b'A' + k as u8) as char
}

fn satu_baris(teks: &str) -> String {
    teks.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn angka_id(n: f64) -> String {
    n.to_string().replace('.', ",")
}

fn tulis_teks(l: &mut Worksheet, r: u32, k: u16, teks: &str, f: &Format) -> Result<(), XlsxError> {
    match satu_baris(teks).as_str() {
        "" => l.write_blank(r, k, f)?,
        t => l.write_with_format(r, k, t, f)?,
    };
    Ok(())
}

fn tulis_harga(l: &mut Worksheet, r: u32, k: u16, harga: Option<f64>, f: &Format) -> Result<(), XlsxError> {
    match harga {
        Some(h) if h.fract() != 0.0 => l.write_with_format(r, k, h, &f.clone().set_num_format(FORMAT_HARGA_DESIMAL))?,
        Some(h) => l.write_with_format(r, k, h, f)?,
        None => l.write_blank(r, k, f)?,
    };
    Ok(())
}

// ── Ekspor ───────────────────────────────────────────────────────────────────

/// Tulis satu usulan ke Excel. Mengembalikan jumlah itemnya.
pub fn ekspor(conn: &Connection, id: i64, path: &str) -> Result<usize, String> {
    let u = baca(conn, id).map_err(|e| e.to_string())?.ok_or("Usulan ini sudah dihapus")?;
    let tahun = conn
        .query_row(
            "SELECT t.tahun FROM usulan_shs u JOIN tahun_anggaran t ON t.id = u.tahun_anggaran_id WHERE u.id = ?1",
            [id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tulis(&u, tahun, path).map_err(|e| e.to_string())?;
    Ok(u.baris.len())
}

fn tulis(u: &Usulan, tahun: i64, path: &str) -> Result<(), XlsxError> {
    let mut buku = Workbook::new();
    lembar_shs(buku.add_worksheet(), u)?;
    let memakai = |dasar: &str| u.baris.iter().filter(|b| b.kertas_kerja.dasar == dasar).collect::<Vec<_>>();
    let survei = memakai("survei");
    if !survei.is_empty() {
        lembar_survei(buku.add_worksheet(), u, &survei, tahun)?;
    }
    let lain: Vec<&Baris> = memakai("tarif").into_iter().chain(memakai("gelondongan")).collect();
    if !lain.is_empty() {
        lembar_dasar(buku.add_worksheet(), &lain)?;
    }
    buku.save(path)
}

fn lembar_shs(l: &mut Worksheet, u: &Usulan) -> Result<(), XlsxError> {
    let huruf = Format::new().set_font_name("Times New Roman").set_font_size(11.0);
    let sel = huruf.clone().set_border(FormatBorder::Thin).set_align(FormatAlign::Top).set_text_wrap();
    let tengah = sel.clone().set_align(FormatAlign::Center);
    let kiri = sel.set_align(FormatAlign::Left);
    let harga = tengah.clone().set_num_format(FORMAT_HARGA);

    l.set_name("SHS")?;
    l.set_landscape().set_paper_size(5).set_print_fit_to_pages(1, 0);
    let mut kolom = vec![
        ("Kode", 22.57), ("Uraian", 56.14), ("Spesifikasi", 24.0), ("Satuan", 14.0), ("Harga", 19.71), ("Rekening 1", 27.43),
    ];
    // Kolom Rekening 2 hanya ada di usulan yang memakainya
    let dua_rekening = u.baris.iter().any(|b| !b.rekening2.trim().is_empty());
    if dua_rekening {
        kolom.push(("Rekening 2", 27.43));
    }
    let kolom_kelompok = kolom.len() as u16;
    kolom.push(("Kelompok", 10.8));
    for (i, (judul, lebar)) in kolom.iter().enumerate() {
        l.set_column_width(i as u16, *lebar)?;
        l.write_with_format(4, i as u16, *judul, &tengah)?;
    }
    for (i, (label, isi)) in [("Nama", &u.nama), ("Jabatan", &u.jabatan), ("Nama OPD", &u.opd)].iter().enumerate() {
        l.write_with_format(i as u32, 0, format!("{label} : {}", isi.trim()), &huruf)?;
    }
    l.set_row_height(4, TINGGI)?;
    for (i, b) in u.baris.iter().enumerate() {
        let r = 5 + i as u32;
        // Uraian yang lebih dari dua baris tetap terbaca utuh
        let baris_teks = b.uraian.chars().count().div_ceil(50).max(b.spesifikasi.chars().count().div_ceil(20)).max(2);
        l.set_row_height(r, TINGGI / 2.0 * baris_teks as f64)?;
        tulis_teks(l, r, 0, &b.kode, &tengah)?;
        tulis_teks(l, r, 1, &b.uraian, &kiri)?;
        tulis_teks(l, r, 2, &b.spesifikasi, &tengah)?;
        tulis_teks(l, r, 3, &b.satuan, &tengah)?;
        tulis_harga(l, r, 4, b.harga, &harga)?;
        tulis_teks(l, r, 5, &b.rekening, &tengah)?;
        if dua_rekening {
            tulis_teks(l, r, 6, &b.rekening2, &tengah)?;
        }
        match JENIS.iter().position(|j| *j == b.kelompok) {
            Some(n) => l.write_with_format(r, kolom_kelompok, n as u32 + 1, &tengah)?,
            None => l.write_blank(r, kolom_kelompok, &tengah)?,
        };
    }
    Ok(())
}

/// Format sel lembar kertas kerja: judul, teks kiri, teks tengah, dan harga.
fn format_kertas() -> [Format; 4] {
    let sel = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top).set_text_wrap();
    [
        sel.clone().set_bold().set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter),
        sel.clone().set_align(FormatAlign::Left),
        sel.clone().set_align(FormatAlign::Center),
        sel.set_align(FormatAlign::Right).set_num_format("#,##0"),
    ]
}

const ROMAWI: [&str; JUMLAH_SURVEI] = ["I", "II", "III"];

fn lembar_survei(l: &mut Worksheet, u: &Usulan, baris: &[&Baris], tahun: i64) -> Result<(), XlsxError> {
    let [judul, kiri, tengah, harga] = format_kertas();
    l.set_name("Kertas Kerja")?;
    l.set_landscape().set_paper_size(5).set_print_fit_to_pages(1, 0);
    let akhir = [
        format!("JUSTIFIKASI HARGA {tahun} (RP)"),
        format!("HARGA X INFLASI {} (RP)", angka_id(u.inflasi)),
        format!("HARGA FINAL SSH {tahun} (RP)"),
    ];
    let awal = ["NO", "KODE KELOMPOK BARANG", "URAIAN KELOMPOK BARANG", "URAIAN BARANG", "SPESIFIKASI", "SATUAN", "TKDN"];
    for (i, j) in awal.iter().enumerate() {
        l.merge_range(0, i as u16, 1, i as u16, j, &judul)?;
    }
    for (i, romawi) in ROMAWI.iter().enumerate() {
        let k = 7 + 2 * i as u16;
        l.merge_range(0, k, 0, k + 1, &format!("SURVEY {romawi}"), &judul)?;
        l.write_with_format(1, k, "HARGA (RP)", &judul)?;
        l.write_with_format(1, k + 1, "NAMA SUPPLIER/LINK SURVEY", &judul)?;
    }
    for (i, j) in akhir.iter().enumerate() {
        l.merge_range(0, 13 + i as u16, 1, 13 + i as u16, j, &judul)?;
    }
    for (k, lebar) in [5, 20, 22, 30, 24, 10, 8, 13, 32, 13, 32, 13, 32, 18, 18, 18].into_iter().enumerate() {
        l.set_column_width(k as u16, lebar)?;
        l.write_with_format(2, k as u16, format!("({})", k + 1), &judul)?;
    }
    l.set_freeze_panes(3, 0)?;

    for (i, b) in baris.iter().enumerate() {
        let r = 3 + i as u32;
        let kk = &b.kertas_kerja;
        let kelompok = super::usulan_shs::daftar_kelompok().iter().find(|d| d.kode == b.kode.trim());
        l.write_with_format(r, 0, i as u32 + 1, &tengah)?;
        tulis_teks(l, r, 1, &b.kode, &tengah)?;
        tulis_teks(l, r, 2, kelompok.map_or("", |d| &d.uraian), &kiri)?;
        tulis_teks(l, r, 3, &b.uraian, &kiri)?;
        tulis_teks(l, r, 4, &b.spesifikasi, &kiri)?;
        tulis_teks(l, r, 5, &b.satuan, &tengah)?;
        tulis_teks(l, r, 6, &kk.tkdn, &tengah)?;
        for n in 0..JUMLAH_SURVEI {
            let k = 7 + 2 * n as u16;
            let s = kk.survei.get(n).cloned().unwrap_or_default();
            tulis_harga(l, r, k, s.harga.filter(|h| *h > 0.0), &harga)?;
            let sumber = s.sumber.trim();
            // Tautan yang ditolak Excel tetap ditulis sebagai teks
            if !sumber.starts_with("http") || l.write_url_with_format(r, k + 1, sumber, &kiri).is_err() {
                tulis_teks(l, r, k + 1, sumber, &kiri)?;
            }
        }
        let n = r + 1;
        match kk.rata_rata() {
            Some(rata) => {
                let adil = rata * u.justifikasi;
                let rumus = Formula::new(format!("=AVERAGE(H{n},J{n},L{n})*{}", u.justifikasi)).set_result(adil.to_string());
                l.write_with_format(r, 13, rumus, &harga)?;
                let rumus = Formula::new(format!("={}{n}*{}", huruf_kolom(13), u.inflasi)).set_result((adil * u.inflasi).to_string());
                l.write_with_format(r, 14, rumus, &harga)?;
            }
            None => {
                l.write_blank(r, 13, &harga)?;
                l.write_blank(r, 14, &harga)?;
            }
        }
        tulis_harga(l, r, 15, b.harga, &harga)?;
    }
    Ok(())
}

fn lembar_dasar(l: &mut Worksheet, baris: &[&Baris]) -> Result<(), XlsxError> {
    let [judul, kiri, tengah, harga] = format_kertas();
    let nilai = harga.clone().set_num_format("#,##0.########");
    let persen = harga.clone().set_num_format("0.######%");
    l.set_name("Dasar Harga")?;
    l.set_landscape().set_paper_size(5).set_print_fit_to_pages(1, 0);
    let kolom = [
        ("NO", 5), ("KODE KELOMPOK", 20), ("URAIAN", 40), ("SATUAN", 14), ("DASAR", 16), ("PERATURAN ATAU ALASAN", 44),
        ("KOMPONEN HITUNGAN", 36), ("NILAI", 18), ("HASIL HITUNGAN (RP)", 20), ("HARGA USULAN (RP)", 20),
    ];
    for (k, (j, lebar)) in kolom.into_iter().enumerate() {
        l.set_column_width(k as u16, lebar)?;
        l.write_with_format(0, k as u16, j, &judul)?;
    }
    l.set_freeze_panes(1, 0)?;
    let mut r = 1;
    for (i, b) in baris.iter().enumerate() {
        let kk = &b.kertas_kerja;
        let faktor = kk.hitungan();
        let tinggi = faktor.len().max(1) as u32;
        for n in 0..tinggi {
            for k in 0..10 {
                l.write_blank(r + n, k, &kiri)?;
            }
        }
        for (n, f) in faktor.iter().enumerate() {
            let (n, v) = (r + n as u32, f.nilai.unwrap_or_default());
            tulis_teks(l, n, 6, &f.uraian, &kiri)?;
            if f.persen {
                l.write_with_format(n, 7, v / 100.0, &persen)?;
            } else {
                // Tanpa ini Excel menampilkan koma di belakang bilangan bulat
                l.write_with_format(n, 7, v, if v.fract() == 0.0 { &harga } else { &nilai })?;
            }
        }
        l.write_with_format(r, 0, i as u32 + 1, &tengah)?;
        tulis_teks(l, r, 1, &b.kode, &tengah)?;
        tulis_teks(l, r, 2, &b.uraian, &kiri)?;
        tulis_teks(l, r, 3, &b.satuan, &tengah)?;
        tulis_teks(l, r, 4, if kk.dasar == "tarif" { "Tarif peraturan" } else { "Gelondongan" }, &tengah)?;
        tulis_teks(l, r, 5, &kk.ketentuan, &kiri)?;
        if faktor.is_empty() {
            tulis_teks(l, r, 6, if kk.cara == "penjelasan" { &kk.penjelasan } else { "" }, &kiri)?;
        } else {
            let hasil: f64 = faktor.iter().filter_map(|f| f.nilai.map(|n| if f.persen { n / 100.0 } else { n })).product();
            let rumus = Formula::new(format!("=PRODUCT(H{}:H{})", r + 1, r + tinggi)).set_result(hasil.to_string());
            l.write_with_format(r, 8, rumus, &harga)?;
        }
        tulis_harga(l, r, 9, b.harga, &harga)?;
        r += tinggi;
    }
    Ok(())
}

// ── Impor ────────────────────────────────────────────────────────────────────

fn teks(d: Option<&Data>) -> String {
    d.map(|d| satu_baris(&d.to_string())).unwrap_or_default()
}

fn nominal(d: Option<&Data>) -> Option<f64> {
    match d? {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        _ => None,
    }
    .filter(|n| *n > 0.0)
}

/// "DPMD_SHS 2027 8 JKN Perangkat Desa" menjadi singkatan, nomor, dan judulnya.
fn baca_nama(nama: &str) -> (Option<String>, String, String) {
    let Some((singkatan, sisa)) = nama.split_once("_SHS ") else { return (None, String::new(), nama.to_string()) };
    let mut kata: Vec<&str> = sisa.split_whitespace().collect();
    if kata.first().is_some_and(|k| k.len() == 4 && k.parse::<u32>().is_ok()) {
        kata.remove(0);
    }
    let nomor = if kata.first().is_some_and(|k| k.parse::<u32>().is_ok()) { kata.remove(0) } else { "" };
    (Some(singkatan.to_string()), nomor.to_string(), kata.join(" "))
}

/// Buat usulan dari berkas Excel berformat usulan DPMD, termasuk survei harganya bila ada.
pub fn impor(conn: &Connection, tahun_id: i64, path: &str) -> Result<i64, String> {
    let mut buku = open_workbook_auto(path).map_err(|e| format!("File tidak bisa dibuka: {e}"))?;
    let lembar: Vec<Range<Data>> =
        buku.sheet_names().to_vec().iter().filter_map(|n| buku.worksheet_range(n).ok()).collect();

    let mut ketemu = None;
    for l in &lembar {
        for (i, b) in l.rows().enumerate() {
            let kolom: HashMap<String, usize> =
                b.iter().enumerate().map(|(k, d)| (teks(Some(d)).to_lowercase(), k)).filter(|(j, _)| !j.is_empty()).collect();
            if ["kode", "uraian", "satuan", "harga"].iter().all(|j| kolom.contains_key(*j)) {
                ketemu = Some((l, i, kolom));
                break;
            }
        }
        if ketemu.is_some() {
            break;
        }
    }
    let (l, judul, kolom) =
        ketemu.ok_or("Format usulan tidak dikenali. Judul Kode, Uraian, Satuan, dan Harga harus ada di satu baris.")?;

    let nama_berkas = std::path::Path::new(path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (singkatan, nomor, judul_usulan) = baca_nama(&nama_berkas);
    let survei = lembar.iter().find_map(baca_survei);

    let mut baris = Vec::new();
    for b in l.rows().skip(judul + 1) {
        let sel = |j: &str| kolom.get(j).and_then(|k| b.get(*k));
        let uraian = teks(sel("uraian"));
        // Catatan di bawah tabel hanya mengisi kolom pertama
        if uraian.is_empty() {
            continue;
        }
        let rekening = teks(sel("rekening 1"));
        let kelompok = sel("kelompok").and_then(|d| teks(Some(d)).parse::<usize>().ok()).and_then(|n| JENIS.get(n.wrapping_sub(1)));
        baris.push(Baris {
            kode: teks(sel("kode")),
            kertas_kerja: survei.as_ref().and_then(|s| s.isi.get(&uraian.to_lowercase())).cloned().unwrap_or_default(),
            uraian,
            spesifikasi: teks(sel("spesifikasi")),
            satuan: teks(sel("satuan")),
            harga: nominal(sel("harga")),
            rekening: if rekening.is_empty() { teks(sel("rekening")) } else { rekening },
            rekening2: teks(sel("rekening 2")),
            kelompok: kelompok.map(|k| k.to_string()).unwrap_or_default(),
            ..Baris::default()
        });
    }
    if baris.is_empty() {
        return Err("Tidak ada item di bawah judul kolomnya".into());
    }

    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let id = buat(&tx, tahun_id).map_err(|e| e.to_string())?;
    let mut u = baca(&tx, id).map_err(|e| e.to_string())?.ok_or("Usulan tidak tersimpan")?;
    for b in l.rows().take(judul) {
        let t = teks(b.first());
        let Some((label, isi)) = t.split_once(':') else { continue };
        let tujuan = match label.trim().to_lowercase().as_str() {
            "nama" => &mut u.nama,
            "jabatan" => &mut u.jabatan,
            "nama opd" => &mut u.opd,
            _ => continue,
        };
        *tujuan = isi.trim().to_string();
    }
    (u.nomor, u.judul) = (nomor, judul_usulan);
    u.singkatan = singkatan.unwrap_or(u.singkatan);
    if let Some(s) = survei {
        u.justifikasi = s.justifikasi.unwrap_or(u.justifikasi);
        u.inflasi = s.inflasi.unwrap_or(u.inflasi);
    }
    for (i, b) in baris.iter_mut().enumerate() {
        b.unik = format!("impor-{id}-{i}");
    }
    u.baris = baris;
    simpan_dalam(&tx, &u)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(id)
}

struct LembarSurvei {
    /// Menurut uraian barang dalam huruf kecil
    isi: HashMap<String, KertasKerja>,
    justifikasi: Option<f64>,
    inflasi: Option<f64>,
}

/// Lembar survei dikenali dari judul "SURVEY I". Isinya mulai di bawah baris nomor kolom.
fn baca_survei(l: &Range<Data>) -> Option<LembarSurvei> {
    let semua: Vec<&[Data]> = l.rows().collect();
    let kepala = semua.iter().position(|b| b.iter().any(|d| teks(Some(d)).eq_ignore_ascii_case("SURVEY I")))?;
    let cari = |awalan: &str| semua[kepala].iter().position(|d| teks(Some(d)).to_uppercase().starts_with(awalan));
    let (uraian, survei) = (cari("URAIAN BARANG")?, cari("SURVEY I")?);
    let (tkdn, adil, kali_inflasi) = (cari("TKDN"), cari("JUSTIFIKASI"), cari("HARGA X INFLASI"));
    let mut hasil = LembarSurvei { isi: HashMap::new(), justifikasi: None, inflasi: None };
    let empat = |n: f64| (n * 10_000.0).round() / 10_000.0;
    for b in &semua[kepala + 1..] {
        let nama = teks(b.get(uraian));
        let kk = KertasKerja {
            dasar: "survei".into(),
            tkdn: teks(tkdn.and_then(|k| b.get(k))),
            survei: (0..JUMLAH_SURVEI)
                .map(|n| Survei { harga: nominal(b.get(survei + 2 * n)), sumber: teks(b.get(survei + 2 * n + 1)) })
                .collect(),
            ..KertasKerja::default()
        };
        let (Some(rata), false) = (kk.rata_rata(), nama.is_empty()) else { continue };
        let a = nominal(adil.and_then(|k| b.get(k)));
        let i = nominal(kali_inflasi.and_then(|k| b.get(k)));
        hasil.justifikasi = hasil.justifikasi.or(a.map(|a| empat(a / rata)));
        hasil.inflasi = hasil.inflasi.or(a.zip(i).map(|(a, i)| empat(i / a)));
        hasil.isi.insert(nama.to_lowercase(), kk);
    }
    Some(hasil)
}

#[cfg(test)]
mod tests {
    use super::super::usulan_shs::{simpan, Faktor};
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute("INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027)", []).unwrap();
        conn
    }

    fn rompi() -> Baris {
        let survei = |harga, sumber: &str| Survei { harga: Some(harga), sumber: sumber.into() };
        Baris {
            unik: "a".into(),
            kode: "1.1.12.01.03.0009".into(),
            uraian: "Rompi Posyandu".into(),
            satuan: "Buah".into(),
            harga: Some(235_000.0),
            rekening: "5.1.02.01.001.00032".into(),
            rekening2: "5.1.02.01.001.00064".into(),
            kelompok: "SSH".into(),
            kertas_kerja: KertasKerja {
                dasar: "survei".into(),
                survei: vec![
                    survei(210_900.0, "https://katalog.inaproc.id/satu/rompi"),
                    survei(211_455.0, "Toko Dua"),
                    survei(212_010.0, "Toko Tiga"),
                ],
                ..KertasKerja::default()
            },
            ..Baris::default()
        }
    }

    fn iuran() -> Baris {
        Baris {
            unik: "b".into(),
            kode: "8.1.02.02.02.0001".into(),
            uraian: "Iuran perangkat desa".into(),
            satuan: "Tahun".into(),
            harga: Some(1_200_000.0),
            rekening: "5.1.02.02.002.00001".into(),
            kelompok: "SBU".into(),
            kertas_kerja: KertasKerja {
                dasar: "tarif".into(),
                ketentuan: "Perpres tentang Jaminan Kesehatan".into(),
                faktor: vec![
                    Faktor { uraian: "Iuran".into(), nilai: Some(4.0), persen: true },
                    Faktor { uraian: "Penghasilan".into(), nilai: Some(2_500_000.0), persen: false },
                    Faktor { uraian: "Bulan".into(), nilai: Some(12.0), persen: false },
                ],
                ..KertasKerja::default()
            },
            ..Baris::default()
        }
    }

    fn ekspor_isi(conn: &Connection, baris: Vec<Baris>, nama: &str) -> std::path::PathBuf {
        let id = buat(conn, 1).unwrap();
        let mut u = baca(conn, id).unwrap().unwrap();
        (u.nama, u.jabatan, u.baris) = ("Nama Pengusul".into(), "Perencana".into(), baris);
        simpan(conn, &u).unwrap();
        let folder = std::env::temp_dir().join(format!("aerarium-usulan-{}-{nama}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("DPMD_SHS 2027 9 Rompi Posyandu.xlsx");
        assert_eq!(ekspor(conn, id, path.to_str().unwrap()).unwrap(), u.baris.len());
        path
    }

    #[test]
    fn tanpa_kertas_kerja_formatnya_seperti_semula() {
        let conn = db();
        let path = ekspor_isi(
            &conn,
            vec![
                Baris { kertas_kerja: KertasKerja::default(), ..iuran() },
                Baris { unik: "c".into(), uraian: "Belum lengkap".into(), ..Baris::default() },
            ],
            "polos",
        );
        let mut buku = open_workbook_auto(&path).unwrap();
        assert_eq!(buku.sheet_names(), ["SHS"]);
        let isi = buku.worksheet_range("SHS").unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
        let baris = |r: u32| (0..8).map(|k| teks(isi.get_value((r, k)))).collect::<Vec<_>>();
        assert_eq!(baris(0)[0], "Nama : Nama Pengusul");
        assert_eq!(baris(4), ["Kode", "Uraian", "Spesifikasi", "Satuan", "Harga", "Rekening 1", "Kelompok", ""]);
        assert_eq!(baris(5), ["8.1.02.02.02.0001", "Iuran perangkat desa", "", "Tahun", "1200000", "5.1.02.02.002.00001", "4", ""]);
        assert_eq!((baris(6)[4].as_str(), baris(6)[6].as_str()), ("", ""));
    }

    #[test]
    fn kertas_kerja_mengikuti_contoh() {
        let conn = db();
        let listrik = Baris {
            unik: "c".into(),
            uraian: "Tagihan listrik".into(),
            kertas_kerja: KertasKerja {
                dasar: "gelondongan".into(),
                cara: "realisasi".into(),
                realisasi: Some(10_000_000.0),
                realisasi_tahun: "2026".into(),
                kenaikan: Some(5.0),
                ..KertasKerja::default()
            },
            ..Baris::default()
        };
        let path = ekspor_isi(&conn, vec![rompi(), iuran(), listrik], "kertas");
        let mut buku = open_workbook_auto(&path).unwrap();
        assert_eq!(buku.sheet_names(), ["SHS", "Kertas Kerja", "Dasar Harga"]);
        let shs = buku.worksheet_range("SHS").unwrap();
        assert_eq!((teks(shs.get_value((4, 6))), teks(shs.get_value((5, 6)))), ("Rekening 2".into(), "5.1.02.01.001.00064".into()));

        // Angka contoh kertas kerja Posyandu 2027: 232.600,5 lalu 235.391,706
        let k = buku.worksheet_range("Kertas Kerja").unwrap();
        let angka = |r, c| nominal(k.get_value((r, c))).unwrap();
        assert!((angka(3, 13) - 232_600.5).abs() < 1e-6 && (angka(3, 14) - 235_391.706).abs() < 1e-6);
        assert_eq!((angka(3, 15), teks(k.get_value((3, 2)))), (235_000.0, "Perlengkapan Dinas".into()));
        assert_eq!(teks(k.get_value((0, 14))), "HARGA X INFLASI 1,012 (RP)");
        // Tarif dan gelondongan tidak ikut di lembar survei
        assert_eq!(k.height(), 4);
        let rumus = buku.worksheet_formula("Kertas Kerja").unwrap();
        assert_eq!(rumus.get_value((3, 13)).unwrap(), "AVERAGE(H4,J4,L4)*1.1");

        let t = buku.worksheet_range("Dasar Harga").unwrap();
        assert_eq!(nominal(t.get_value((1, 8))).unwrap().round(), 1_200_000.0);
        assert_eq!((teks(t.get_value((4, 4))), nominal(t.get_value((4, 8))).unwrap().round()), ("Gelondongan".into(), 10_500_000.0));
        assert_eq!(t.height(), 6);

        // Dibaca kembali dengan isi yang sama
        let id = impor(&conn, 1, path.to_str().unwrap()).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
        let u = baca(&conn, id).unwrap().unwrap();
        assert_eq!((u.singkatan.as_str(), u.nomor.as_str(), u.judul.as_str()), ("DPMD", "9", "Rompi Posyandu"));
        assert_eq!((u.nama.as_str(), u.justifikasi, u.inflasi, u.diajukan), ("Nama Pengusul", 1.1, 1.012, false));
        assert_eq!(u.baris[0], Baris { unik: u.baris[0].unik.clone(), ..rompi() });
        assert_eq!((u.baris[1].harga, u.baris[1].kelompok.as_str()), (Some(1_200_000.0), "SBU"));
        assert_ne!(u.baris[0].unik, u.baris[1].unik);
    }

    #[test]
    fn nama_berkas_dibaca() {
        assert_eq!(baca_nama("DPMD_SHS 2027 8 JKN Desa"), (Some("DPMD".into()), "8".into(), "JKN Desa".into()));
        assert_eq!(baca_nama("DPMD_SHS 2027 JKN Desa"), (Some("DPMD".into()), "".into(), "JKN Desa".into()));
        assert_eq!(baca_nama("Kertas kerja"), (None, "".into(), "Kertas kerja".into()));
    }
}
