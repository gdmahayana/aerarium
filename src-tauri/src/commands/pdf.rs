//! Penulis PDF sederhana untuk laporan bertabel: judul, tabel yang berlanjut antarhalaman dengan
//! kepala berulang, dan paragraf. Memakai Helvetica bawaan pembaca PDF, jadi tanpa berkas huruf.

use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

/// Lebar huruf Helvetica dari spasi sampai "~", per seribu ukuran huruf
const LEBAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const LEBAR_TEBAL: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// A4 mendatar, dalam poin
const HALAMAN: (f32, f32) = (841.89, 595.28);
pub const TEPI: f32 = 36.0;
const SELA: f32 = 3.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Rata {
    Kiri,
    Tengah,
    Kanan,
}

pub struct Kolom {
    pub judul: &'static str,
    pub lebar: f32,
    pub rata: Rata,
}

#[derive(Default)]
pub struct Baris {
    pub sel: Vec<String>,
    /// Satu teks selebar tabel, dari sel pertama
    pub melebar: bool,
    pub tebal: bool,
    pub arsir: bool,
    /// Tidak ditinggal di akhir halaman tanpa baris sesudahnya
    pub lanjut: bool,
}

/// Latin-1; huruf di luar itu diganti padanan sederhananya
fn bait(teks: &str) -> Vec<u8> {
    teks.chars()
        .map(|c| match c {
            ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32 as u8,
            '\u{2013}' | '\u{2014}' => b'-',
            '\u{2018}' | '\u{2019}' => b'\'',
            '\u{201c}' | '\u{201d}' => b'"',
            c if c.is_whitespace() => b' ',
            _ => b'?',
        })
        .collect()
}

fn lebar(teks: &str, ukuran: f32, tebal: bool) -> f32 {
    let tabel = if tebal { &LEBAR_TEBAL } else { &LEBAR };
    let jumlah: u32 = bait(teks).iter().map(|b| tabel.get((*b as usize).wrapping_sub(32)).copied().unwrap_or(600) as u32).sum();
    jumlah as f32 * ukuran / 1000.0
}

/// Pecah teks per kata; kata yang lebih panjang dari kolomnya dipecah per huruf.
fn bungkus(teks: &str, batas: f32, ukuran: f32, tebal: bool) -> Vec<String> {
    let mut hasil = Vec::new();
    let mut baris = String::new();
    for kata in teks.split_whitespace() {
        let coba = if baris.is_empty() { kata.to_string() } else { format!("{baris} {kata}") };
        if lebar(&coba, ukuran, tebal) <= batas {
            baris = coba;
            continue;
        }
        if !baris.is_empty() {
            hasil.push(std::mem::take(&mut baris));
        }
        for c in kata.chars() {
            if !baris.is_empty() && lebar(&format!("{baris}{c}"), ukuran, tebal) > batas {
                hasil.push(std::mem::take(&mut baris));
            }
            baris.push(c);
        }
    }
    if !baris.is_empty() || hasil.is_empty() {
        hasil.push(baris);
    }
    hasil
}

pub struct Dokumen {
    halaman: Vec<Content>,
    /// Jarak dari atas halaman
    y: f32,
}

impl Dokumen {
    pub fn baru() -> Self {
        Dokumen { halaman: vec![Content::new()], y: TEPI }
    }

    pub fn halaman_baru(&mut self) {
        self.halaman.push(Content::new());
        self.y = TEPI;
    }

    fn muat(&self, tinggi: f32) -> bool {
        // Sisakan tempat untuk nomor halaman
        self.y + tinggi <= HALAMAN.1 - TEPI - 14.0
    }

    /// Pindah halaman bila `tinggi` tidak muat lagi
    pub fn sediakan(&mut self, tinggi: f32) {
        if !self.muat(tinggi) {
            self.halaman_baru();
        }
    }

    pub fn jarak(&mut self, tinggi: f32) {
        self.y += tinggi;
    }

    fn tulis(isi: &mut Content, x: f32, y: f32, teks: &str, ukuran: f32, tebal: bool) {
        isi.begin_text();
        isi.set_font(Name(if tebal { b"F2" } else { b"F1" }), ukuran);
        isi.next_line(x, HALAMAN.1 - y);
        isi.show(Str(&bait(teks)));
        isi.end_text();
    }

    fn letakkan(&mut self, (x, luas): (f32, f32), y: f32, teks: &str, ukuran: f32, tebal: bool, rata: Rata) {
        let sisa = luas - lebar(teks, ukuran, tebal);
        let x = x + match rata { Rata::Kiri => 0.0, Rata::Tengah => sisa / 2.0, Rata::Kanan => sisa };
        if let Some(isi) = self.halaman.last_mut() {
            Self::tulis(isi, x, y, teks, ukuran, tebal);
        }
    }

    /// Paragraf di lajur mulai `x` selebar `luas`
    pub fn teks(&mut self, x: f32, luas: f32, teks: &str, ukuran: f32, tebal: bool, rata: Rata) {
        for baris in bungkus(teks, luas, ukuran, tebal) {
            self.sediakan(ukuran * 1.35);
            self.letakkan((x, luas), self.y + ukuran, &baris, ukuran, tebal, rata);
            self.y += ukuran * 1.35;
        }
    }

    pub fn tabel(&mut self, kolom: &[Kolom], baris: &[Baris], ukuran: f32) {
        let kepala = Baris { sel: kolom.iter().map(|k| k.judul.to_string()).collect(), tebal: true, ..Default::default() };
        let tinggi_kepala = Self::tinggi(kolom, &kepala, ukuran);
        self.sediakan(tinggi_kepala + ukuran * 5.0);
        self.baris(kolom, &kepala, ukuran, true);
        for (i, b) in baris.iter().enumerate() {
            // Baris yang harus sehalaman: yang berturut-turut `lanjut`, beserta satu baris sesudahnya
            let sampai = baris[i..].iter().position(|n| !n.lanjut).map_or(baris.len(), |n| i + n + 1);
            if !self.muat(baris[i..sampai].iter().map(|n| Self::tinggi(kolom, n, ukuran)).sum()) {
                self.halaman_baru();
                self.baris(kolom, &kepala, ukuran, true);
            }
            self.baris(kolom, b, ukuran, false);
        }
    }

    fn sel<'a>(kolom: &[Kolom], b: &'a Baris) -> Vec<(f32, &'a str, usize)> {
        if b.melebar {
            return vec![(kolom.iter().map(|k| k.lebar).sum(), b.sel.first().map_or("", |s| s), 0)];
        }
        kolom.iter().zip(&b.sel).enumerate().map(|(i, (k, s))| (k.lebar, s.as_str(), i)).collect()
    }

    fn tinggi(kolom: &[Kolom], b: &Baris, ukuran: f32) -> f32 {
        let baris = Self::sel(kolom, b).iter().map(|(l, s, _)| bungkus(s, l - 2.0 * SELA, ukuran, b.tebal).len()).max().unwrap_or(1);
        baris as f32 * ukuran * 1.25 + 2.0 * SELA
    }

    fn baris(&mut self, kolom: &[Kolom], b: &Baris, ukuran: f32, kepala: bool) {
        let tinggi = Self::tinggi(kolom, b, ukuran);
        let mut x = TEPI;
        for (luas, teks, i) in Self::sel(kolom, b) {
            if let Some(isi) = self.halaman.last_mut() {
                isi.set_line_width(0.5).set_stroke_gray(0.6);
                isi.rect(x, HALAMAN.1 - self.y - tinggi, luas, tinggi);
                if kepala || b.arsir {
                    isi.set_fill_gray(if kepala { 0.86 } else { 0.94 }).fill_nonzero_and_stroke().set_fill_gray(0.0);
                } else {
                    isi.stroke();
                }
            }
            let rata = if kepala { Rata::Tengah } else if b.melebar { Rata::Kiri } else { kolom[i].rata };
            for (n, t) in bungkus(teks, luas - 2.0 * SELA, ukuran, b.tebal).iter().enumerate() {
                let y = self.y + SELA + ukuran * (0.95 + 1.25 * n as f32);
                self.letakkan((x + SELA, luas - 2.0 * SELA), y, t, ukuran, b.tebal, rata);
            }
            x += luas;
        }
        self.y += tinggi;
    }

    pub fn selesai(mut self, judul: &str) -> Vec<u8> {
        let jumlah = self.halaman.len();
        for (i, isi) in self.halaman.iter_mut().enumerate() {
            let teks = format!("Halaman {} dari {jumlah}", i + 1);
            let x = HALAMAN.0 - TEPI - lebar(&teks, 8.0, false);
            Self::tulis(isi, x, HALAMAN.1 - TEPI + 8.0, &teks, 8.0, false);
        }
        let (katalog, pohon, biasa, tebal, info) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
        let id = |i: usize, isi: bool| Ref::new(6 + 2 * i as i32 + isi as i32);
        let mut pdf = Pdf::new();
        pdf.catalog(katalog).pages(pohon);
        pdf.document_info(info).title(pdf_writer::TextStr(judul));
        pdf.pages(pohon).kids((0..jumlah).map(|i| id(i, false))).count(jumlah as i32);
        for (nomor, nama) in [(biasa, "Helvetica"), (tebal, "Helvetica-Bold")] {
            pdf.type1_font(nomor).base_font(Name(nama.as_bytes())).encoding_predefined(Name(b"WinAnsiEncoding"));
        }
        for (i, isi) in self.halaman.into_iter().enumerate() {
            let mut halaman = pdf.page(id(i, false));
            halaman.media_box(Rect::new(0.0, 0.0, HALAMAN.0, HALAMAN.1)).parent(pohon).contents(id(i, true));
            halaman.resources().fonts().pair(Name(b"F1"), biasa).pair(Name(b"F2"), tebal);
            halaman.finish();
            pdf.stream(id(i, true), &isi.finish());
        }
        pdf.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teks_dibungkus_menurut_lebar_kolom() {
        assert_eq!(lebar("0,00", 10.0, false), 19.46);
        assert_eq!(bungkus("satu dua tiga", 40.0, 10.0, false), ["satu dua", "tiga"]);
        // Kode tanpa spasi tetap tidak keluar dari kolomnya
        assert!(bungkus("5.1.02.01.001.00024", 40.0, 10.0, false).iter().all(|b| lebar(b, 10.0, false) <= 40.0));
        assert_eq!(bungkus("", 40.0, 10.0, false), [""]);
    }
}
