//! Laporan realisasi keuangan dan fisik dalam PDF atau Excel. Angkanya sudah dihitung di halaman
//! Realisasi Fisik (src/lib/fisik.ts), jadi yang tercetak sama dengan yang terlihat.

use std::path::Path;

use rust_xlsxwriter::*;
use serde::Deserialize;

use super::bandingkan::angka;
use super::pdf::{Baris, Dokumen, Kolom, Rata, TEPI};
use super::realisasi::BULAN;

#[derive(Debug, Deserialize)]
pub struct Laporan {
    pub opd: String,
    pub tahun: i64,
    pub bulan: usize,
    /// Kosong bila tidak digabung, jadi kolom fisiknya tidak dicetak
    pub gabungan: Option<String>,
    pub catatan: Vec<String>,
    pub tempat_tanggal: String,
    pub jabatan: String,
    pub nama: String,
    /// Lampiran fisik per item
    pub rincian: bool,
    /// Program, lalu kegiatan dan sub kegiatannya, berurutan
    pub baris: Vec<Isi>,
    /// Rekap per bidang; kosong bila tidak diminta
    pub bidang: Vec<Isi>,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Tingkat {
    Bidang,
    Program,
    Kegiatan,
    Sub,
    /// Angka baris di atasnya tanpa gaji dan TPP; tidak ikut dijumlah
    TanpaGaji,
}

impl Tingkat {
    fn dalam(self) -> usize {
        match self {
            Tingkat::Bidang | Tingkat::Program => 1,
            Tingkat::Kegiatan => 2,
            Tingkat::Sub => 3,
            Tingkat::TanpaGaji => 4,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Isi {
    pub tingkat: Tingkat,
    /// Untuk bidang, jumlah sub kegiatannya
    pub kode: String,
    pub uraian: String,
    pub pagu: f64,
    pub realisasi: Option<f64>,
    pub fisik: Option<f64>,
    pub keterangan: String,
    /// Hanya untuk sub kegiatan
    #[serde(default)]
    pub item: Vec<Item>,
}

#[derive(Debug, Deserialize)]
pub struct Item {
    pub rekening: String,
    pub uraian: String,
    pub metode: String,
    pub target: String,
    pub diterima: String,
    pub persen: f64,
    pub bukti: String,
}

type Hasil<T> = Result<T, String>;

/// Yang belum selesai tidak pernah dibulatkan menjadi 100%
fn persen(n: f64) -> f64 {
    if n < 1.0 { n.min(0.9999) } else { n }
}

fn tulis_persen(n: f64) -> String {
    format!("{:.2}", persen(n) * 100.0).replace('.', ",")
}

impl Laporan {
    fn periode(&self) -> String {
        format!("Sampai dengan {} {}", BULAN[self.bulan - 1], self.tahun)
    }
}

/// Pagu, dan realisasi keuangan bila LPJ-nya ada
fn jumlah(baris: &[Isi]) -> (f64, Option<f64>) {
    let atas = || baris.iter().filter(|b| b.tingkat.dalam() == 1);
    (atas().map(|b| b.pagu).sum(), atas().filter_map(|b| b.realisasi).reduce(|a, b| a + b))
}

/// Baris yang jumlahnya menjadi angka baris `i`, atau seluruh laporan bila None
fn anak(baris: &[Isi], i: Option<usize>) -> Vec<usize> {
    let (mulai, dalam) = i.map_or((0, 0), |i| (i + 1, baris[i].tingkat.dalam()));
    (mulai..baris.len()).take_while(|&j| baris[j].tingkat.dalam() > dalam).filter(|&j| baris[j].tingkat.dalam() == dalam + 1).collect()
}

fn bagian(realisasi: Option<f64>, pagu: f64) -> Option<f64> {
    realisasi.filter(|_| pagu > 0.0).map(|r| r / pagu)
}

/// Judul kolom kedua dan ketiga
const KEPALA_UTAMA: [&str; 2] = ["Kode", "Program / Kegiatan / Sub Kegiatan"];
const KEPALA_BIDANG: [&str; 2] = ["Jumlah Sub Kegiatan", "Bidang"];

const JUDUL: &str = "LAPORAN REALISASI KEUANGAN DAN FISIK";

/// Formatnya menurut akhiran berkas: .pdf atau .xlsx
pub fn tulis(l: &Laporan, path: &str) -> Hasil<()> {
    if !(1..=12).contains(&l.bulan) {
        return Err("Bulan tidak dikenal".into());
    }
    match Path::new(path).extension().map(|x| x.to_string_lossy().to_lowercase()).as_deref() {
        Some("pdf") => std::fs::write(path, susun_pdf(l)).map_err(|e| e.to_string()),
        Some("xlsx") => susun_excel(l).and_then(|mut b| b.save(path)).map_err(|e| e.to_string()),
        _ => Err("Nama berkas harus berakhiran .pdf atau .xlsx".into()),
    }
}

fn susun_pdf(l: &Laporan) -> Vec<u8> {
    const LUAS: f32 = 769.0;
    let mut d = Dokumen::baru();
    d.teks(TEPI, LUAS, JUDUL, 13.0, true, Rata::Tengah);
    d.teks(TEPI, LUAS, &l.opd, 11.0, true, Rata::Tengah);
    d.teks(TEPI, LUAS, &l.periode(), 10.0, false, Rata::Tengah);
    d.jarak(10.0);

    let kolom = |judul, lebar, rata| Kolom { judul, lebar, rata };
    tabel_pdf(&mut d, l, KEPALA_UTAMA, &l.baris);
    if !l.bidang.is_empty() {
        d.jarak(12.0);
        d.sediakan(110.0);
        d.teks(TEPI, LUAS, "Rekap per Bidang", 10.0, true, Rata::Kiri);
        d.jarak(4.0);
        tabel_pdf(&mut d, l, KEPALA_BIDANG, &l.bidang);
    }

    d.jarak(8.0);
    for c in &l.catatan {
        d.teks(TEPI, LUAS, c, 8.0, false, Rata::Kiri);
    }
    d.jarak(12.0);
    d.sediakan(110.0);
    let (x, luas) = (TEPI + LUAS - 260.0, 260.0);
    d.teks(x, luas, kosong_titik(&l.tempat_tanggal), 10.0, false, Rata::Tengah);
    d.teks(x, luas, &l.jabatan, 10.0, false, Rata::Tengah);
    d.jarak(48.0);
    d.teks(x, luas, kosong_titik(&l.nama), 10.0, true, Rata::Tengah);

    if l.rincian {
        d.halaman_baru();
        d.teks(TEPI, LUAS, "Lampiran: Realisasi Fisik per Item", 11.0, true, Rata::Kiri);
        d.teks(TEPI, LUAS, &l.periode(), 9.0, false, Rata::Kiri);
        d.jarak(6.0);
        let k = [
            kolom("Kode Rekening", 92.0, Rata::Kiri), kolom("Uraian", 262.0, Rata::Kiri), kolom("Cara Menghitung", 90.0, Rata::Kiri),
            kolom("Target", 100.0, Rata::Kanan), kolom("Diterima", 80.0, Rata::Kanan), kolom("Fisik (%)", 45.0, Rata::Kanan), kolom("Bukti", 100.0, Rata::Kiri),
        ];
        let mut baris = Vec::new();
        for s in l.baris.iter().filter(|s| !s.item.is_empty()) {
            baris.push(Baris { sel: vec![format!("{} {}", s.kode, s.uraian)], melebar: true, tebal: true, arsir: true, lanjut: true });
            baris.extend(s.item.iter().map(|i| Baris {
                sel: vec![
                    i.rekening.clone(), i.uraian.clone(), i.metode.clone(), i.target.clone(), i.diterima.clone(), tulis_persen(i.persen), i.bukti.clone(),
                ],
                ..Default::default()
            }));
        }
        d.tabel(&k, &baris, 7.5);
    }
    d.selesai(&format!("Laporan Realisasi {} {}", BULAN[l.bulan - 1], l.tahun))
}

fn tabel_pdf(d: &mut Dokumen, l: &Laporan, kepala: [&'static str; 2], isi: &[Isi]) {
    let fisik = l.gabungan.is_some();
    let kolom = |judul, lebar, rata| Kolom { judul, lebar, rata };
    let mut k = vec![
        kolom("No", 26.0, Rata::Tengah), kolom(kepala[0], 92.0, Rata::Kiri),
        kolom(kepala[1], if fisik { 241.0 } else { 296.0 }, Rata::Kiri),
        kolom("Pagu (Rp)", 88.0, Rata::Kanan), kolom("Realisasi Keuangan (Rp)", 88.0, Rata::Kanan), kolom("Keuangan (%)", 55.0, Rata::Kanan),
    ];
    if fisik {
        k.push(kolom("Fisik (%)", 55.0, Rata::Kanan));
    }
    k.push(kolom("Jumlah Item", 124.0, Rata::Kiri));
    let atau = |n: Option<f64>, f: &dyn Fn(f64) -> String| n.map_or("-".to_string(), f);
    let rupiah = |n: f64| angka(n.round());
    let mut nomor = 0;
    let mut baris: Vec<Baris> = isi
        .iter()
        .map(|b| {
            let mut sel = vec![
                urutan(b.tingkat, &mut nomor).map_or(String::new(), |n| n.to_string()), b.kode.clone(), b.uraian.clone(), rupiah(b.pagu),
                atau(b.realisasi, &rupiah), atau(bagian(b.realisasi, b.pagu), &tulis_persen),
            ];
            if fisik {
                sel.push(atau(b.fisik, &tulis_persen));
            }
            sel.push(b.keterangan.clone());
            let kelompok = matches!(b.tingkat, Tingkat::Program | Tingkat::Kegiatan);
            Baris {
                sel, melebar: false, tebal: kelompok, arsir: b.tingkat == Tingkat::Program,
                lanjut: kelompok || (b.tingkat == Tingkat::TanpaGaji && kepala == KEPALA_UTAMA),
            }
        })
        .collect();
    let (pagu, realisasi) = jumlah(isi);
    let mut sel = vec![String::new(), String::new(), "Jumlah".into(), rupiah(pagu), atau(realisasi, &rupiah), atau(bagian(realisasi, pagu), &tulis_persen)];
    sel.resize(k.len(), String::new());
    baris.push(Baris { sel, tebal: true, arsir: true, ..Default::default() });
    d.tabel(&k, &baris, 8.0);
}

/// Hanya sub kegiatan dan bidang yang bernomor
fn urutan(t: Tingkat, nomor: &mut u32) -> Option<u32> {
    matches!(t, Tingkat::Sub | Tingkat::Bidang).then(|| {
        *nomor += 1;
        *nomor
    })
}

fn kosong_titik(teks: &str) -> &str {
    if teks.trim().is_empty() { "........................................" } else { teks }
}

fn susun_excel(l: &Laporan) -> Result<Workbook, XlsxError> {
    let mut buku = Workbook::new();
    let tengah = Format::new().set_align(FormatAlign::Center).set_bold();
    let garis = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top);
    let teks = garis.clone().set_text_wrap();
    let f_persen = garis.clone().set_num_format("0.00%");
    let kepala = garis.clone().set_bold().set_text_wrap().set_align(FormatAlign::Center).set_background_color(Color::RGB(0xD9E2EC));
    let judul = garis.clone().set_bold().set_background_color(Color::RGB(0xEEF2F6));

    let s = buku.add_worksheet().set_name("Per Sub Kegiatan")?;
    let (akhir, mut b) = lembar_excel(s, l, KEPALA_UTAMA, &l.baris)?;
    for c in &l.catatan {
        s.write(b, 0, c.as_str())?;
        b += 1;
    }
    b += 1;
    let kiri = akhir - 2;
    let tanda = Format::new().set_align(FormatAlign::Center);
    for (jarak, t, f) in [(0, kosong_titik(&l.tempat_tanggal), &tanda), (1, l.jabatan.as_str(), &tanda), (5, kosong_titik(&l.nama), &tengah)] {
        s.merge_range(b + jarak, kiri, b + jarak, akhir, t, f)?;
    }
    if !l.bidang.is_empty() {
        lembar_excel(buku.add_worksheet().set_name("Per Bidang")?, l, KEPALA_BIDANG, &l.bidang)?;
    }

    if l.rincian {
        let s = buku.add_worksheet().set_name("Fisik per Item")?;
        let kolom = [("Kode Rekening", 22.0), ("Uraian", 55.0), ("Cara Menghitung", 20.0), ("Target", 22.0), ("Diterima", 16.0), ("Fisik (%)", 10.0), ("Bukti", 36.0)];
        for (k, (nama, lebar)) in kolom.iter().enumerate() {
            s.write_with_format(0, k as u16, *nama, &kepala)?;
            s.set_column_width(k as u16, *lebar)?;
        }
        let kanan = garis.clone().set_align(FormatAlign::Right);
        let mut b = 1;
        for x in l.baris.iter().filter(|x| !x.item.is_empty()) {
            s.merge_range(b, 0, b, 6, &format!("{} {}", x.kode, x.uraian), &judul)?;
            b += 1;
            for i in &x.item {
                for (k, t, f) in [
                    (0, &i.rekening, &teks), (1, &i.uraian, &teks), (2, &i.metode, &teks), (3, &i.target, &kanan), (4, &i.diterima, &kanan), (6, &i.bukti, &teks),
                ] {
                    s.write_with_format(b, k, t.as_str(), f)?;
                }
                s.write_with_format(b, 5, persen(i.persen), &f_persen)?;
                b += 1;
            }
        }
        s.set_freeze_panes(1, 0)?;
        s.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_repeat_rows(0, 0)?;
    }
    Ok(buku)
}

/// Kepala, tabel, dan jumlahnya. Mengembalikan kolom terakhir dan baris kosong sesudah tabel.
fn lembar_excel(s: &mut Worksheet, l: &Laporan, judul_kolom: [&str; 2], isi: &[Isi]) -> Result<(u16, u32), XlsxError> {
    const KEPALA: u32 = 4;
    let tengah = Format::new().set_align(FormatAlign::Center).set_bold();
    let garis = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top).set_text_wrap();
    let kepala = garis.clone().set_bold().set_align(FormatAlign::Center).set_background_color(Color::RGB(0xD9E2EC));
    let judul = garis.clone().set_bold().set_background_color(Color::RGB(0xEEF2F6));
    let fisik = l.gabungan.is_some();
    let mut kolom = vec![
        ("No", 5.0), (judul_kolom[0], 19.0), (judul_kolom[1], 55.0), ("Pagu (Rp)", 18.0), ("Realisasi Keuangan (Rp)", 18.0), ("Keuangan (%)", 11.0),
    ];
    if fisik {
        kolom.push(("Fisik (%)", 11.0));
    }
    kolom.push(("Jumlah Item", 36.0));
    let akhir = kolom.len() as u16 - 1;
    for (b, t) in [JUDUL, l.opd.as_str(), &l.periode()].into_iter().enumerate() {
        s.merge_range(b as u32, 0, b as u32, akhir, t, &tengah)?;
    }
    for (k, (nama, lebar)) in kolom.iter().enumerate() {
        s.write_with_format(KEPALA, k as u16, *nama, &kepala)?;
        s.set_column_width(k as u16, *lebar)?;
    }

    // Jumlah dan persen keuangan berupa rumus, supaya ikut berubah kalau angkanya dikoreksi di Excel
    let baris = |i: usize| KEPALA + 1 + i as u32;
    let uang = |s: &mut Worksheet, i: usize, jumlah: &[usize], pagu: f64, realisasi: Option<f64>, f: &Format| -> Result<(), XlsxError> {
        let b = baris(i);
        let (rupiah, persen) = (f.clone().set_num_format("#,##0"), f.clone().set_num_format("0.00%"));
        for (k, huruf, n) in [(3, 'D', Some(pagu)), (4, 'E', realisasi)] {
            match n {
                Some(n) if jumlah.is_empty() => s.write_with_format(b, k, n, &rupiah)?,
                Some(n) => {
                    let sel: Vec<_> = jumlah.iter().map(|&j| format!("{huruf}{}", baris(j) + 1)).collect();
                    s.write_with_format(b, k, Formula::new(format!("={}", sel_jumlah(&sel))).set_result(n.to_string()), &rupiah)?
                }
                None => s.write_with_format(b, k, "-", &rupiah)?,
            };
        }
        match bagian(realisasi, pagu) {
            Some(n) => s.write_with_format(b, 5, Formula::new(format!("=IF(D{0}>0,E{0}/D{0},0)", b + 1)).set_result(n.to_string()), &persen)?,
            None => s.write_with_format(b, 5, "-", &persen)?,
        };
        Ok(())
    };
    let mut nomor = 0;
    for (i, x) in isi.iter().enumerate() {
        let b = baris(i);
        let f = match x.tingkat {
            Tingkat::Program => judul.clone(),
            Tingkat::Kegiatan => garis.clone().set_bold(),
            Tingkat::TanpaGaji => garis.clone().set_italic(),
            _ => garis.clone(),
        };
        match urutan(x.tingkat, &mut nomor) {
            Some(n) => s.write_with_format(b, 0, n, &f)?,
            None => s.write_blank(b, 0, &f)?,
        };
        s.write_with_format(b, 1, x.kode.as_str(), &f)?;
        s.write_with_format(b, 2, x.uraian.as_str(), &f)?;
        uang(s, i, &anak(isi, Some(i)), x.pagu, x.realisasi, &f)?;
        if fisik {
            let f = f.clone().set_num_format("0.00%");
            match x.fisik {
                Some(n) => s.write_with_format(b, 6, persen(n), &f)?,
                None => s.write_with_format(b, 6, "-", &f)?,
            };
        }
        s.write_with_format(b, akhir, x.keterangan.as_str(), &f)?;
    }
    let (pagu, realisasi) = jumlah(isi);
    for k in 0..=akhir {
        s.write_blank(baris(isi.len()), k, &judul)?;
    }
    s.write_with_format(baris(isi.len()), 2, "Jumlah", &judul)?;
    uang(s, isi.len(), &anak(isi, None), pagu, realisasi, &judul)?;
    s.set_freeze_panes(KEPALA + 1, 3)?;
    s.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_repeat_rows(KEPALA, KEPALA)?;
    Ok((akhir, baris(isi.len()) + 2))
}

/// SUM menerima paling banyak 255 isian, jadi dipecah
fn sel_jumlah(sel: &[String]) -> String {
    sel.chunks(200).map(|s| format!("SUM({})", s.join(","))).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{open_workbook, Data, Reader, Xlsx};

    fn contoh(gabungan: Option<&str>) -> Laporan {
        let isi = |tingkat, kode: &str, pagu, realisasi, fisik| Isi {
            tingkat, kode: kode.into(), uraian: "Uraian".into(), pagu, realisasi, fisik, keterangan: "1 selesai".into(), item: Vec::new(),
        };
        let mut sub = isi(Tingkat::Sub, "1.01.1.01.1", 1000.0, Some(250.0), Some(0.99999));
        sub.item.push(Item {
            rekening: "5.1".into(), uraian: "Kertas".into(), metode: "Volume".into(), target: "50 Rim".into(), diterima: "30".into(),
            persen: 0.6, bukti: "BAST 1".into(),
        });
        Laporan {
            opd: "Dinas".into(), tahun: 2030, bulan: 6, gabungan: gabungan.map(Into::into), catatan: vec!["Catatan".into()], tempat_tanggal: String::new(),
            jabatan: "Kepala".into(), nama: String::new(), rincian: true,
            baris: vec![
                isi(Tingkat::Program, "1.01", 2000.0, Some(250.0), Some(0.5)),
                isi(Tingkat::TanpaGaji, "", 500.0, Some(50.0), Some(0.1)),
                isi(Tingkat::Kegiatan, "1.01.1.01", 2000.0, Some(250.0), Some(0.5)),
                sub,
                isi(Tingkat::Sub, "1.01.1.01.2", 1000.0, None, None),
                isi(Tingkat::Program, "1.02", 300.0, None, None),
                isi(Tingkat::Kegiatan, "1.02.1.01", 300.0, None, None),
                isi(Tingkat::Sub, "1.02.1.01.1", 300.0, None, None),
            ],
            bidang: vec![isi(Tingkat::Bidang, "3", 2300.0, Some(250.0), Some(0.4)), isi(Tingkat::TanpaGaji, "", 800.0, Some(50.0), Some(0.1))],
        }
    }

    #[test]
    fn excel_dan_pdf_berisi_angka_yang_sama() {
        let f = std::env::temp_dir().join(format!("aerarium-laporan-{}", std::process::id()));
        std::fs::create_dir_all(&f).unwrap();
        let path = |nama: &str| f.join(nama).to_string_lossy().into_owned();
        tulis(&contoh(Some("Bobot pagu")), &path("a.xlsx")).unwrap();
        let mut buku: Xlsx<_> = open_workbook(path("a.xlsx")).unwrap();
        let r = buku.worksheet_range("Per Sub Kegiatan").unwrap();
        let sel = |b, k| r.get_value((b, k)).cloned().unwrap_or(Data::Empty);
        assert_eq!(sel(2, 0).to_string(), "Sampai dengan Juni 2030");
        // Yang belum selesai tidak terbaca 100%, dan tanpa LPJ ditulis "-"
        assert_eq!((sel(8, 5).to_string().as_str(), sel(8, 6)), ("0.25", Data::Float(0.9999)));
        assert_eq!((sel(9, 4).to_string().as_str(), sel(9, 6).to_string().as_str()), ("-", "-"));
        assert_eq!((sel(13, 3).to_string().as_str(), sel(13, 4).to_string().as_str()), ("2300", "250"));
        // Jumlahnya dari tingkat tepat di bawahnya, tanpa baris "Tanpa gaji"
        let rumus = buku.worksheet_formula("Per Sub Kegiatan").unwrap();
        let rumus = |b| rumus.get_value((b, 3)).cloned().unwrap_or_default();
        assert_eq!([rumus(5), rumus(7), rumus(13)], ["SUM(D8)", "SUM(D9,D10)", "SUM(D6,D11)"]);
        let bidang = buku.worksheet_range("Per Bidang").unwrap();
        assert_eq!(bidang.get_value((7, 3)).unwrap().to_string(), "2300");
        assert!(buku.worksheet_range("Fisik per Item").is_ok());

        tulis(&contoh(None), &path("b.pdf")).unwrap();
        assert!(std::fs::read(path("b.pdf")).unwrap().starts_with(b"%PDF"));
        assert!(tulis(&contoh(None), &path("b.txt")).is_err());
        assert_eq!((tulis_persen(0.5054545), tulis_persen(0.99999), tulis_persen(1.0)), ("50,55".into(), "99,99".into(), "100,00".into()));
        std::fs::remove_dir_all(f).unwrap();
    }
}
