//! Anggaran kas SKPD: rencana penarikan dana per bulan tiap rekening belanja.
//!
//! Dasar: PP 12/2019 pasal 134 dan Permendagri 77/2020, Lampiran, bagian Penyiapan Anggaran
//! Kas (hlm. 225-228). Disusun dari DPA, disampaikan ke Kuasa BUD paling lambat 3 hari sejak
//! DPA disahkan, dan menjadi dasar SPD. Pergeseran anggaran diikuti pergeseran anggaran kas.
//!
//! Rencananya dikunci dengan kode, bukan id, dan selalu dibandingkan dengan DPA, DPPA, atau
//! pergeseran terakhir. Karena itu uji coba tidak pernah mengubahnya.

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::*;
use serde::{Deserialize, Serialize};

use super::rekening::uraian_tampil;
use super::{anggaran, pergeseran, ruang_kerja};
use crate::models::ruang_kerja::Isi;

type Hasil<T> = Result<T, String>;
pub type Bulanan = [f64; 12];

fn e(x: impl ToString) -> String {
    x.to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Baris {
    pub kode: String,
    pub uraian: String,
    /// Dibulatkan ke rupiah; 0 bila rekeningnya sudah tidak ada di dasar yang berlaku
    pub anggaran: f64,
    pub bulan: Bulanan,
    /// Isi catatan pembandingnya, untuk melihat yang bergeser antar bulan
    #[serde(default)]
    pub semula: Option<Bulanan>,
}

impl Baris {
    fn terbagi(&self) -> f64 {
        self.bulan.iter().sum()
    }
    /// Positif berarti masih ada yang belum dibagi
    fn selisih(&self) -> f64 {
        self.anggaran - self.terbagi()
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Sub {
    pub kode: String,
    pub uraian: String,
    pub rekening: Vec<Baris>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Dasar {
    pub nama: String,
    /// None selama belum ada DPA: rencananya dihitung dari anggaran utama
    pub penetapan_id: Option<i64>,
    pub tanggal: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Catatan {
    pub id: i64,
    /// Nama tag resmi yang menjadi dasarnya
    pub nama: String,
    pub tanggal: String,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct AnggaranKas {
    pub tahun: i64,
    pub dasar: Dasar,
    pub sub: Vec<Sub>,
    /// Terbaru lebih dulu
    pub catatan: Vec<Catatan>,
    /// Isi saat ini sama dengan catatan terakhir, dan dasarnya masih berlaku
    pub sudah_dicatat: bool,
    /// Catatan yang menjadi `semula`: yang terbaru di antara yang isinya berbeda
    pub nama_semula: Option<String>,
}

type Kunci = (String, String);
type PerBaris = BTreeMap<Kunci, Bulanan>;

// ── Baca ─────────────────────────────────────────────────────────────────────

fn baca_rencana(conn: &Connection, anggaran_id: i64) -> rusqlite::Result<PerBaris> {
    let mut hasil = PerBaris::new();
    let mut stmt = conn.prepare(
        "SELECT kode_sub_kegiatan, kode_rekening, bulan, nominal FROM anggaran_kas WHERE anggaran_id = ?1",
    )?;
    let mut rows = stmt.query([anggaran_id])?;
    while let Some(r) = rows.next()? {
        let bulan: usize = r.get(2)?;
        hasil.entry((r.get(0)?, r.get(1)?)).or_default()[bulan - 1] = r.get(3)?;
    }
    Ok(hasil)
}

fn per_baris(sub: &[Sub]) -> PerBaris {
    sub.iter()
        .flat_map(|s| s.rekening.iter().map(|b| ((s.kode.clone(), b.kode.clone()), b.bulan)))
        .filter(|(_, bulan)| bulan.iter().any(|n| *n != 0.0))
        .collect()
}

/// Isi tag resmi terakhir, atau anggaran utama sebelum ada DPA.
pub(super) fn isi_dasar(conn: &Connection, anggaran_id: i64) -> Hasil<(Dasar, Isi)> {
    // Penetapan format lama hanya berisi total per sub kegiatan, jadi tidak bisa dibagi per rekening
    let resmi = pergeseran::asal(conn, anggaran_id)?.filter(|p| p.sampai_item);
    Ok(match resmi {
        Some(p) => {
            let isi = ruang_kerja::dari_json(&anggaran::get_penetapan_json(conn, p.id)?)?;
            (Dasar { nama: p.nama, penetapan_id: Some(p.id), tanggal: p.dasar.tanggal }, isi)
        }
        None => {
            let isi = ruang_kerja::isi_utama(conn, anggaran_id)?;
            (Dasar { nama: "Anggaran utama".into(), penetapan_id: None, tanggal: None }, isi)
        }
    })
}

fn baca_dasar(conn: &Connection, anggaran_id: i64) -> Hasil<(Dasar, Vec<Sub>)> {
    let (dasar, isi) = isi_dasar(conn, anggaran_id)?;
    let mut sub: Vec<Sub> = Vec::new();
    for s in isi.sub_kegiatan {
        // Rekening yang sama bisa muncul lebih dari sekali di satu sub kegiatan
        let mut rekening: BTreeMap<String, (String, f64)> = BTreeMap::new();
        for r in &s.rekening {
            let total: f64 = r.pengelompokan.iter().flat_map(|p| &p.keterangan).flat_map(|k| &k.item).map(|i| i.total()).sum();
            rekening.entry(r.kode.clone()).or_insert((r.uraian.clone(), 0.0)).1 += total;
        }
        let rekening = rekening
            .into_iter()
            .map(|(kode, (uraian, total))| Baris {
                uraian: uraian_tampil(&kode, uraian),
                kode,
                anggaran: total.round(),
                bulan: [0.0; 12],
                semula: None,
            })
            .filter(|b| b.anggaran > 0.0)
            .collect();
        sub.push(Sub { kode: s.kode, uraian: s.uraian, rekening });
    }
    sub.sort_by(|a, b| a.kode.cmp(&b.kode));
    Ok((dasar, sub))
}

/// Rekening yang masih punya rencana kas tetapi sudah hilang dari dasarnya tetap ditampilkan
/// dengan anggaran 0, supaya kasnya terlihat harus dipindahkan.
fn baris_ada<'a>(conn: &Connection, sub: &'a mut Vec<Sub>, (kode_sub, kode): &Kunci) -> Hasil<&'a mut Baris> {
    let nama = |sql: &str, kode: &str| -> Hasil<String> {
        Ok(conn.query_row(sql, [kode], |r| r.get(0)).optional().map_err(e)?.unwrap_or_default())
    };
    let i = match sub.iter().position(|s| s.kode == *kode_sub) {
        Some(i) => i,
        None => {
            let uraian = nama("SELECT uraian FROM master_sub_kegiatan WHERE kode = ?1 ORDER BY aktif DESC, id LIMIT 1", kode_sub)?;
            sub.push(Sub { kode: kode_sub.clone(), uraian, rekening: Vec::new() });
            sub.sort_by(|a, b| a.kode.cmp(&b.kode));
            sub.iter().position(|s| s.kode == *kode_sub).ok_or("Sub kegiatan tidak ditemukan")?
        }
    };
    let rekening = &mut sub[i].rekening;
    let j = match rekening.iter().position(|b| b.kode == *kode) {
        Some(j) => j,
        None => {
            let uraian = uraian_tampil(kode, nama("SELECT uraian FROM rekening WHERE kode = ?1", kode)?);
            rekening.push(Baris { kode: kode.clone(), uraian, anggaran: 0.0, bulan: [0.0; 12], semula: None });
            rekening.len() - 1
        }
    };
    Ok(&mut rekening[j])
}

fn baca_catatan(conn: &Connection, anggaran_id: i64) -> Hasil<Vec<(Catatan, i64, PerBaris)>> {
    let nama: HashMap<i64, String> =
        anggaran::get_penetapan(conn, anggaran_id)?.into_iter().map(|p| (p.id, p.nama)).collect();
    let mut stmt = conn
        .prepare("SELECT id, penetapan_id, tanggal, data_json FROM anggaran_kas_catatan WHERE anggaran_id = ?1 ORDER BY id DESC")
        .map_err(e)?;
    let mentah = stmt
        .query_map([anggaran_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(e)?
        .collect::<rusqlite::Result<Vec<(i64, i64, String, String)>>>()
        .map_err(e)?;
    mentah
        .into_iter()
        .map(|(id, penetapan_id, tanggal, json)| {
            let sub: Vec<Sub> = serde_json::from_str(&json).map_err(e)?;
            let isi = per_baris(&sub);
            let total = isi.values().flatten().sum();
            let nama = nama.get(&penetapan_id).cloned().unwrap_or_default();
            Ok((Catatan { id, nama, tanggal, total }, penetapan_id, isi))
        })
        .collect()
}

pub fn baca(conn: &Connection, anggaran_id: i64) -> Hasil<AnggaranKas> {
    let tahun = conn
        .query_row(
            "SELECT t.tahun FROM anggaran a JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE a.id = ?1",
            [anggaran_id],
            |r| r.get(0),
        )
        .map_err(e)?;
    let (dasar, mut sub) = baca_dasar(conn, anggaran_id)?;
    let rencana = baca_rencana(conn, anggaran_id).map_err(e)?;
    for (kunci, bulan) in &rencana {
        baris_ada(conn, &mut sub, kunci)?.bulan = *bulan;
    }
    let catatan = baca_catatan(conn, anggaran_id)?;
    let sudah_dicatat =
        catatan.first().is_some_and(|(_, penetapan, isi)| Some(*penetapan) == dasar.penetapan_id && *isi == rencana);
    let pembanding = catatan.iter().find(|(_, _, isi)| *isi != rencana);
    if let Some((_, _, isi)) = pembanding {
        for kunci in isi.keys() {
            baris_ada(conn, &mut sub, kunci)?;
        }
        for s in &mut sub {
            for b in &mut s.rekening {
                b.semula = Some(isi.get(&(s.kode.clone(), b.kode.clone())).copied().unwrap_or_default());
            }
        }
    }
    let nama_semula = pembanding.map(|(c, ..)| c.nama.clone());
    for s in &mut sub {
        s.rekening.sort_by(|a, b| a.kode.cmp(&b.kode));
    }
    sub.retain(|s| !s.rekening.is_empty());
    Ok(AnggaranKas { tahun, dasar, sub, catatan: catatan.into_iter().map(|c| c.0).collect(), sudah_dicatat, nama_semula })
}

// ── Pembagian ────────────────────────────────────────────────────────────────

/// Bagi nominal menurut bobot tiap bulan, dibulatkan ke bawah ke ribuan. Sisa pembulatannya
/// masuk ke bulan berbobot yang terakhir, jadi jumlahnya selalu tepat.
fn bagi(nominal: f64, bobot: &Bulanan) -> Bulanan {
    let mut hasil = [0.0; 12];
    let jumlah: f64 = bobot.iter().sum();
    let Some(akhir) = bobot.iter().rposition(|b| *b > 0.0) else { return hasil };
    for (h, b) in hasil.iter_mut().zip(bobot).take(akhir) {
        *h = (nominal * b / jumlah / 1000.0).floor() * 1000.0;
    }
    hasil[akhir] = nominal - hasil.iter().sum::<f64>();
    hasil
}

/// Samakan rencana dengan anggarannya hanya dengan mengubah bulan `mulai` (0-11) dan sesudahnya,
/// karena bulan sebelumnya sudah berjalan. Kalau pengurangannya lebih besar dari yang tersisa,
/// kelebihannya tetap ada dan terlihat.
fn sesuaikan_baris(b: &mut Baris, mulai: usize) {
    let selisih = b.selisih();
    let mut sisa = [0.0; 12];
    sisa[mulai..].copy_from_slice(&b.bulan[mulai..]);
    if selisih > 0.0 {
        if sisa.iter().sum::<f64>() == 0.0 {
            sisa[mulai..].fill(1.0);
        }
        for (n, t) in b.bulan.iter_mut().zip(bagi(selisih, &sisa)) {
            *n += t;
        }
    } else if selisih < 0.0 {
        let mut kurang = (-selisih).min(sisa.iter().sum());
        let potong = bagi(kurang, &sisa);
        for i in mulai..12 {
            let p = potong[i].min(b.bulan[i]);
            b.bulan[i] -= p;
            kurang -= p;
        }
        // Sisa pembulatan bisa melebihi isi bulan terakhir, jadi diambil dari bulan sebelumnya
        for i in (mulai..12).rev() {
            let p = kurang.min(b.bulan[i]);
            b.bulan[i] -= p;
            kurang -= p;
        }
    }
}

// ── Tulis ────────────────────────────────────────────────────────────────────

fn tulis(conn: &Connection, anggaran_id: i64, sub: &str, rekening: &str, bulan: &Bulanan) -> Hasil<()> {
    if bulan.iter().any(|n| !n.is_finite() || *n < 0.0) {
        return Err("Nominal anggaran kas tidak boleh minus".into());
    }
    conn.execute(
        "DELETE FROM anggaran_kas WHERE anggaran_id = ?1 AND kode_sub_kegiatan = ?2 AND kode_rekening = ?3",
        params![anggaran_id, sub, rekening],
    )
    .map_err(e)?;
    for (i, n) in bulan.iter().enumerate().filter(|(_, n)| **n > 0.0) {
        conn.execute(
            "INSERT INTO anggaran_kas (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![anggaran_id, sub, rekening, i as i64 + 1, n.round()],
        )
        .map_err(e)?;
    }
    Ok(())
}

pub fn simpan(conn: &Connection, anggaran_id: i64, kode_sub: &str, kode_rekening: &str, bulan: &Bulanan) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    tulis(&tx, anggaran_id, kode_sub, kode_rekening, bulan)?;
    tx.commit().map_err(e)
}

/// Ubah baris yang dipilih `hitung` (mengembalikan true bila berubah), dan tulis sekaligus.
fn ubah(conn: &Connection, anggaran_id: i64, mut hitung: impl FnMut(&str, &mut Baris) -> bool) -> Hasil<usize> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let mut n = 0;
    for mut s in baca(&tx, anggaran_id)?.sub {
        for b in &mut s.rekening {
            if hitung(&s.kode, b) {
                tulis(&tx, anggaran_id, &s.kode, &b.kode, &b.bulan)?;
                n += 1;
            }
        }
    }
    tx.commit().map_err(e)?;
    Ok(n)
}

/// Bagi rata ke bulan yang dipilih (1-12), mengganti isian sebelumnya. Tanpa `kode_rekening`
/// berarti semua rekening di sub kegiatan itu.
pub fn bagi_rata(conn: &Connection, anggaran_id: i64, kode_sub: &str, kode_rekening: Option<&str>, bulan: &[usize]) -> Hasil<usize> {
    let mut bobot = [0.0; 12];
    for b in bulan {
        *bobot.get_mut(b.wrapping_sub(1)).ok_or("Bulan tidak dikenal")? = 1.0;
    }
    if bulan.is_empty() {
        return Err("Pilih paling sedikit satu bulan".into());
    }
    ubah(conn, anggaran_id, |sub, b| {
        let kena = sub == kode_sub && kode_rekening.is_none_or(|k| k == b.kode);
        if kena {
            b.bulan = bagi(b.anggaran, &bobot);
        }
        kena
    })
}

/// Isi rekening yang masih kosong. `gaji` adalah rencana per bulan dari alat bantu Gaji & TPP
/// menurut kode rekening, dipakai sebagai perbandingan antar bulan; lainnya dibagi rata.
pub fn isi_kosong(conn: &Connection, anggaran_id: i64, gaji: &HashMap<String, Bulanan>) -> Hasil<usize> {
    ubah(conn, anggaran_id, |_, b| {
        let kosong = b.anggaran > 0.0 && b.terbagi() == 0.0;
        if kosong {
            let bobot = gaji
                .get(&b.kode)
                .filter(|g| g.iter().all(|n| n.is_finite() && *n >= 0.0) && g.iter().any(|n| *n > 0.0))
                .copied()
                .unwrap_or([1.0; 12]);
            b.bulan = bagi(b.anggaran, &bobot);
        }
        kosong
    })
}

pub fn sesuaikan(conn: &Connection, anggaran_id: i64, mulai: usize) -> Hasil<usize> {
    if !(1..=12).contains(&mulai) {
        return Err("Bulan tidak dikenal".into());
    }
    ubah(conn, anggaran_id, |_, b| {
        let semula = b.bulan;
        sesuaikan_baris(b, mulai - 1);
        b.bulan != semula
    })
}

/// Catat rencana saat ini sebagai anggaran kas untuk DPA, DPPA, atau pergeseran yang berlaku.
/// Seperti tag resmi, catatannya tetap dan hanya bisa dibuat bila ada dasarnya.
pub fn catat(conn: &Connection, anggaran_id: i64, tanggal: &str) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let kas = baca(&tx, anggaran_id)?;
    let penetapan = kas.dasar.penetapan_id.ok_or("Anggaran kas dicatat setelah ada tag DPA. Rencananya tetap tersimpan.")?;
    let sah: bool = tx.query_row("SELECT date(?1) IS ?1", [tanggal], |r| r.get(0)).map_err(e)?;
    if !sah {
        return Err(format!("Tanggal tidak valid: {tanggal}"));
    }
    if kas.dasar.tanggal.as_deref().is_some_and(|t| tanggal < t) {
        return Err(format!("Tanggalnya sebelum pengesahan {}", kas.dasar.nama));
    }
    let beda = kas.sub.iter().flat_map(|s| &s.rekening).filter(|b| b.selisih() != 0.0).count();
    if beda > 0 {
        return Err(format!("{beda} rekening belum sama dengan {}", kas.dasar.nama));
    }
    if kas.sudah_dicatat {
        return Err("Anggaran kas ini sudah dicatat".into());
    }
    let mut sub = kas.sub;
    for s in &mut sub {
        s.rekening.retain(|b| b.anggaran > 0.0);
        s.rekening.iter_mut().for_each(|b| b.semula = None);
    }
    sub.retain(|s| !s.rekening.is_empty());
    if sub.is_empty() {
        return Err("Belum ada anggaran yang bisa dicatat".into());
    }
    tx.execute(
        "INSERT INTO anggaran_kas_catatan (anggaran_id, penetapan_id, tanggal, data_json) VALUES (?1, ?2, ?3, ?4)",
        params![anggaran_id, penetapan, tanggal, serde_json::to_string(&sub).map_err(e)?],
    )
    .map_err(e)?;
    tx.commit().map_err(e)
}

// ── Ekspor ───────────────────────────────────────────────────────────────────

const BULAN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Ags", "Sep", "Okt", "Nov", "Des"];
const TRIWULAN: [&str; 4] = ["Triwulan I", "Triwulan II", "Triwulan III", "Triwulan IV"];

fn jumlahkan<'a>(baris: impl IntoIterator<Item = &'a Bulanan>) -> Bulanan {
    baris.into_iter().fold([0.0; 12], |mut a, b| {
        a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        a
    })
}

struct Gaya {
    judul: Format,
    kepala: Format,
    teks: Format,
    angka: Format,
    teks_tebal: Format,
    angka_tebal: Format,
}

/// Kepala tabel dua baris seperti format hlm. 228, dan mengembalikan baris isi pertama.
fn kepala(l: &mut Worksheet, g: &Gaya, judul: &[String], kolom_awal: &[(&str, f64)], kolom_akhir: &[&str]) -> Result<u32, XlsxError> {
    let awal = kolom_awal.len() as u16;
    let lebar = awal + 12 + kolom_akhir.len() as u16;
    for (i, j) in judul.iter().enumerate() {
        l.merge_range(i as u32, 0, i as u32, lebar - 1, j, &g.judul)?;
    }
    let r = judul.len() as u32 + 1;
    for (k, (nama, lebar)) in kolom_awal.iter().enumerate() {
        l.merge_range(r, k as u16, r + 1, k as u16, nama, &g.kepala)?;
        l.set_column_width(k as u16, *lebar)?;
    }
    for (t, nama) in TRIWULAN.iter().enumerate() {
        let k = awal + t as u16 * 3;
        l.merge_range(r, k, r, k + 2, nama, &g.kepala)?;
    }
    for (b, nama) in BULAN.iter().enumerate() {
        l.write_with_format(r + 1, awal + b as u16, *nama, &g.kepala)?;
        l.set_column_width(awal + b as u16, 14)?;
    }
    for (i, nama) in kolom_akhir.iter().enumerate() {
        l.merge_range(r, awal + 12 + i as u16, r + 1, awal + 12 + i as u16, nama, &g.kepala)?;
        l.set_column_width(awal + 12 + i as u16, 12)?;
    }
    l.set_freeze_panes(r + 2, awal)?;
    l.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_repeat_rows(r, r + 1)?;
    Ok(r + 2)
}

fn isi_baris(l: &mut Worksheet, r: u32, teks: &[&str], angka: &[f64], ft: &Format, fa: &Format) -> Result<(), XlsxError> {
    for (k, t) in teks.iter().enumerate() {
        l.write_with_format(r, k as u16, *t, ft)?;
    }
    for (k, n) in angka.iter().enumerate() {
        l.write_with_format(r, (teks.len() + k) as u16, *n, fa)?;
    }
    Ok(())
}

pub fn ekspor(conn: &Connection, anggaran_id: i64, path: &str) -> Hasil<()> {
    let kas = baca(conn, anggaran_id)?;
    susun_buku(&kas).and_then(|mut b| b.save(path)).map_err(e)
}

fn susun_buku(kas: &AnggaranKas) -> Result<Workbook, XlsxError> {
    let garis = || Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Top);
    let g = Gaya {
        judul: Format::new().set_bold().set_align(FormatAlign::Center),
        kepala: garis().set_bold().set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter)
            .set_background_color(Color::RGB(0xBFBFBF)).set_text_wrap(),
        teks: garis().set_text_wrap(),
        angka: garis().set_num_format("#,##0"),
        teks_tebal: garis().set_text_wrap().set_bold(),
        angka_tebal: garis().set_num_format("#,##0").set_bold(),
    };
    let mut buku = Workbook::new();
    let dasar = match &kas.dasar.tanggal {
        Some(t) => format!("Dasar: {} tanggal {t}", kas.dasar.nama),
        None => format!("Dasar: {}, belum ada DPA", kas.dasar.nama),
    };
    let judul = |nama: &str| vec![nama.to_string(), format!("TAHUN ANGGARAN {}", kas.tahun), dasar.clone()];
    let nilai = |anggaran: f64, bulan: &Bulanan| -> Vec<f64> { std::iter::once(anggaran).chain(*bulan).collect() };
    let semua: Vec<&Baris> = kas.sub.iter().flat_map(|s| &s.rekening).collect();
    let total = jumlahkan(semua.iter().map(|b| &b.bulan));
    let total_anggaran: f64 = semua.iter().map(|b| b.anggaran).sum();

    // Lembar 1 mengikuti format Anggaran Kas SKPD. Pembagian UP/GU, LS, dan TU diisi sendiri.
    let l = buku.add_worksheet().set_name("Anggaran Kas SKPD")?;
    let awal = [("Kode", 20.0), ("Sub Kegiatan", 45.0), ("Jumlah Anggaran", 17.0)];
    let mut r = kepala(l, &g, &judul("ANGGARAN KAS SKPD"), &awal, &["UP/GU", "LS", "TU"])?;
    for s in &kas.sub {
        let bulan = jumlahkan(s.rekening.iter().map(|b| &b.bulan));
        let anggaran = s.rekening.iter().map(|b| b.anggaran).sum();
        isi_baris(l, r, &[&s.kode, &s.uraian], &nilai(anggaran, &bulan), &g.teks, &g.angka)?;
        for k in 15..18 {
            l.write_blank(r, k, &g.teks)?;
        }
        r += 1;
    }
    l.merge_range(r, 0, r, 1, "Jumlah Rencana Belanja Per Bulan", &g.teks_tebal)?;
    for (k, n) in nilai(total_anggaran, &total).iter().enumerate() {
        l.write_with_format(r, 2 + k as u16, *n, &g.angka_tebal)?;
    }
    l.merge_range(r + 1, 0, r + 1, 1, "Jumlah Rencana Belanja Per Triwulan", &g.teks_tebal)?;
    l.write_with_format(r + 1, 2, total_anggaran, &g.angka_tebal)?;
    for t in 0..4u16 {
        let k = 3 + t * 3;
        l.merge_range(r + 1, k, r + 1, k + 2, "", &g.angka_tebal)?;
        l.write_with_format(r + 1, k, total[t as usize * 3..][..3].iter().sum::<f64>(), &g.angka_tebal)?;
    }

    let l = buku.add_worksheet().set_name("Per Rekening")?;
    let mut r = kepala(l, &g, &judul("RENCANA PENARIKAN DANA PER REKENING"),
        &[("Kode", 20.0), ("Uraian", 45.0), ("Jumlah Anggaran", 17.0)], &["Belum dibagi"])?;
    for s in &kas.sub {
        let bulan = jumlahkan(s.rekening.iter().map(|b| &b.bulan));
        let mut n = nilai(s.rekening.iter().map(|b| b.anggaran).sum(), &bulan);
        n.push(s.rekening.iter().map(Baris::selisih).sum());
        isi_baris(l, r, &[&s.kode, &s.uraian], &n, &g.teks_tebal, &g.angka_tebal)?;
        r += 1;
        for b in &s.rekening {
            let mut n = nilai(b.anggaran, &b.bulan);
            n.push(b.selisih());
            isi_baris(l, r, &[&b.kode, &b.uraian], &n, &g.teks, &g.angka)?;
            r += 1;
        }
    }
    let mut n = nilai(total_anggaran, &total);
    n.push(semua.iter().map(|b| b.selisih()).sum());
    isi_baris(l, r, &["", "Jumlah"], &n, &g.teks_tebal, &g.angka_tebal)?;

    if let Some(nama) = &kas.nama_semula {
        let l = buku.add_worksheet().set_name("Perubahan")?;
        let mut r = kepala(l, &g, &judul(&format!("PERUBAHAN ANGGARAN KAS DARI {}", nama.to_uppercase())),
            &[("Sub Kegiatan", 20.0), ("Rekening", 20.0), ("Uraian", 45.0), ("", 10.0), ("Jumlah", 17.0)], &[])?;
        for s in &kas.sub {
            for b in &s.rekening {
                let Some(semula) = b.semula.filter(|m| *m != b.bulan) else { continue };
                let mut beda = b.bulan;
                beda.iter_mut().zip(semula).for_each(|(x, y)| *x -= y);
                for (nama, isi) in [("Semula", semula), ("Menjadi", b.bulan), ("Selisih", beda)] {
                    let (ft, fa) = if nama == "Selisih" { (&g.teks_tebal, &g.angka_tebal) } else { (&g.teks, &g.angka) };
                    isi_baris(l, r, &[&s.kode, &b.kode, &b.uraian, nama], &nilai(isi.iter().sum(), &isi), ft, fa)?;
                    r += 1;
                }
            }
        }
    }
    Ok(buku)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::anggaran::{DasarHukum, Persetujuan, TetapkanInput};
    use calamine::{open_workbook, Data, Reader, Xlsx};

    const SUB: &str = "S1";
    const A: &str = "5.1.02.01.001.90001";
    const B: &str = "5.1.02.01.001.90002";
    const GAJI: &str = "5.1.01.01.001.90001";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2027, 1);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO master_program (id, kode, uraian) VALUES (901, 'P', 'P');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (901, 901, 'K', 'K');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (901, 901, '{SUB}', 'Sub satu');
             INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '{A}', 'ATK', 6), (902, '{B}', 'Kertas', 6), (903, '{GAJI}', 'Gaji', 6);
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 901, 9000000);
             INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901), (2, 1, 902), (3, 1, 903);
             INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) SELECT id, id, 'x' FROM rincian_rekening;
             INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) SELECT id, id, 'y' FROM rincian_rekening;
             INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga) VALUES
                (1, 1, 'a', 'bh', 1, 1000000), (2, 2, 'b', 'bh', 1, 600000), (3, 3, 'g', 'th', 1, 7000000);"
        ))
        .unwrap();
        conn
    }

    fn t(x: &str) -> Option<String> {
        Some(x.into())
    }

    fn dpa(conn: &Connection) {
        let dasar = DasarHukum {
            tanggal: t("2027-01-04"), perda_nomor: t("1"), perda_tanggal: t("2026-12-30"),
            perkada_nomor: t("2"), perkada_tanggal: t("2026-12-31"), ..Default::default()
        };
        anggaran::tetapkan(conn, TetapkanInput { anggaran_id: 1, jenis: "DPA".into(), rekam_id: None, dasar }).unwrap();
    }

    fn baris(conn: &Connection, kode: &str) -> Baris {
        baca(conn, 1).unwrap().sub[0].rekening.iter().find(|b| b.kode == kode).unwrap().clone()
    }

    #[test]
    fn pembagian_selalu_tepat_sejumlah_anggaran() {
        let h = bagi(1_000_001.0, &[1.0; 12]);
        assert_eq!((h[0], h[11], h.iter().sum::<f64>()), (83_000.0, 87_001.0, 1_000_001.0));
        let mut bobot = [0.0; 12];
        (bobot[2], bobot[5]) = (1.0, 3.0);
        assert_eq!(bagi(1000.0, &bobot)[5], 1000.0);
        assert_eq!(bagi(4_000_000.0, &bobot)[2], 1_000_000.0);
    }

    #[test]
    fn penyesuaian_tidak_menyentuh_bulan_yang_lewat() {
        let mut b = Baris { kode: "".into(), uraian: "".into(), anggaran: 1500.0, bulan: [100.0; 12], semula: None };
        sesuaikan_baris(&mut b, 9);
        assert_eq!((b.bulan[..9].iter().sum::<f64>(), b.selisih()), (900.0, 0.0));
        // Pengurangan yang tidak dibulatkan ke ribuan tetap tidak membuat bulan mana pun minus
        b.anggaran = 1000.0;
        sesuaikan_baris(&mut b, 9);
        assert_eq!((b.bulan[..9].iter().sum::<f64>(), b.selisih()), (900.0, 0.0));
        assert!(b.bulan.iter().all(|n| *n >= 0.0));
        // Yang sudah lewat lebih besar dari anggaran barunya: kelebihannya tetap terlihat
        b.anggaran = 700.0;
        sesuaikan_baris(&mut b, 9);
        assert_eq!(b.selisih(), -200.0);
    }

    #[test]
    fn isi_otomatis_memakai_rencana_gaji_dan_tidak_menimpa() {
        let conn = db();
        bagi_rata(&conn, 1, SUB, Some(A), &[3, 9]).unwrap();
        let mut gaji = [500.0; 12];
        gaji[2] = 1000.0;
        gaji[5] = 1000.0;
        assert_eq!(isi_kosong(&conn, 1, &HashMap::from([(GAJI.to_string(), gaji)])).unwrap(), 2);
        assert_eq!(baris(&conn, A).bulan[2], 500_000.0);
        assert_eq!((baris(&conn, GAJI).bulan[0], baris(&conn, GAJI).bulan[2]), (500_000.0, 1_000_000.0));
        assert_eq!(baris(&conn, B).bulan, [50_000.0; 12]);
        assert!(baca(&conn, 1).unwrap().sub.iter().flat_map(|s| &s.rekening).all(|b| b.selisih() == 0.0));
        assert_eq!(isi_kosong(&conn, 1, &HashMap::new()).unwrap(), 0);
        assert!(bagi_rata(&conn, 1, SUB, None, &[]).is_err());
        assert!(bagi_rata(&conn, 1, SUB, None, &[0]).is_err());
        assert!(simpan(&conn, 1, SUB, A, &[-1.0; 12]).is_err());
    }

    #[test]
    fn dicatat_untuk_dpa_lalu_ikut_bergeser() {
        let conn = db();
        isi_kosong(&conn, 1, &HashMap::new()).unwrap();
        assert!(catat(&conn, 1, "2027-01-05").unwrap_err().contains("DPA"));
        dpa(&conn);
        assert!(catat(&conn, 1, "2027-01-03").is_err());
        catat(&conn, 1, "2027-01-05").unwrap();
        let kas = baca(&conn, 1).unwrap();
        assert!(kas.sudah_dicatat && kas.nama_semula.is_none());
        assert!(catat(&conn, 1, "2027-01-05").is_err());

        // Mengubah anggaran utama tidak menggeser kas sampai pergeserannya disahkan
        conn.execute_batch("UPDATE rincian_item SET harga = 1300000 WHERE id = 1; UPDATE rincian_item SET harga = 300000 WHERE id = 2;").unwrap();
        assert!(baca(&conn, 1).unwrap().sudah_dicatat);
        let dasar = DasarHukum {
            tanggal: t("2027-07-10"),
            persetujuan: vec![Persetujuan { pejabat: "ppkd".into(), tanggal: t("2027-07-09"), ..Default::default() }],
            ..Default::default()
        };
        anggaran::tetapkan(&conn, TetapkanInput { anggaran_id: 1, jenis: "PERGESERAN_DPA".into(), rekam_id: None, dasar }).unwrap();
        let kas = baca(&conn, 1).unwrap();
        assert_eq!((kas.dasar.nama.as_str(), kas.sudah_dicatat), ("Pergeseran DPA 1", false));
        assert_eq!((baris(&conn, A).selisih(), baris(&conn, B).selisih()), (300_000.0, -300_000.0));
        assert!(catat(&conn, 1, "2027-07-12").unwrap_err().contains("2 rekening"));

        assert_eq!(sesuaikan(&conn, 1, 7).unwrap(), 2);
        let b = baris(&conn, B);
        assert_eq!((b.bulan[5], b.bulan[6], b.semula.unwrap()[6]), (50_000.0, 0.0, 50_000.0));
        catat(&conn, 1, "2027-07-12").unwrap();
        let kas = baca(&conn, 1).unwrap();
        assert!(kas.sudah_dicatat);
        assert_eq!(kas.nama_semula.as_deref(), Some("DPA"));
        assert_eq!(kas.catatan.iter().map(|c| (c.nama.as_str(), c.total)).collect::<Vec<_>>(), [("Pergeseran DPA 1", 8_600_000.0), ("DPA", 8_600_000.0)]);
        assert!(conn.execute("DELETE FROM anggaran_kas_catatan", []).is_err());
        assert!(conn.execute("UPDATE anggaran_kas_catatan SET tanggal = 'x'", []).is_err());

        let path = std::env::temp_dir().join(format!("aerarium-kas-{}.xlsx", std::process::id()));
        ekspor(&conn, 1, path.to_str().unwrap()).unwrap();
        let mut buku: Xlsx<_> = open_workbook(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(buku.sheet_names(), ["Anggaran Kas SKPD", "Per Rekening", "Perubahan"]);
        let l = buku.worksheet_range("Anggaran Kas SKPD").unwrap();
        let sel = |r, k| l.get_value((r, k)).cloned().unwrap_or(Data::Empty);
        assert_eq!((sel(6, 0), sel(6, 2)), (Data::String(SUB.into()), Data::Float(8_600_000.0)));
        let triwulan: f64 = [3, 6, 9, 12].iter().map(|k| match sel(8, *k) { Data::Float(n) => n, _ => 0.0 }).sum();
        assert_eq!(triwulan, 8_600_000.0);
    }

    #[test]
    fn rekening_yang_hilang_dari_dasar_tetap_terlihat() {
        let conn = db();
        isi_kosong(&conn, 1, &HashMap::new()).unwrap();
        conn.execute("DELETE FROM rincian_item WHERE id = 2", []).unwrap();
        assert_eq!((baris(&conn, B).anggaran, baris(&conn, B).selisih()), (0.0, -600_000.0));
        sesuaikan(&conn, 1, 1).unwrap();
        assert!(baca(&conn, 1).unwrap().sub[0].rekening.iter().all(|b| b.kode != B));
    }
}
