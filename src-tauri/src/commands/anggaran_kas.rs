//! Anggaran kas SKPD: rencana penarikan dana per bulan tiap rekening belanja.
//!
//! Dasar: PP 12/2019 pasal 134 dan Permendagri 77/2020, Lampiran, bagian Penyiapan Anggaran
//! Kas (hlm. 225-228). Disusun dari DPA, disampaikan ke Kuasa BUD paling lambat 3 hari sejak
//! DPA disahkan, dan menjadi dasar SPD. Pergeseran anggaran diikuti pergeseran anggaran kas.
//!
//! Rencananya dikunci dengan kode, bukan id, dan selalu dibandingkan dengan DPA, DPPA, atau
//! pergeseran terakhir. Karena itu uji coba tidak pernah mengubahnya.
//!
//! Yang dibagi adalah volume tiap item; nominal rekening dihitung dari volume kali harganya.
//! Item dikenali dari id-nya, yang tetap sama di rekam, tag, dan uji coba.

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::*;

use super::jalur::{Kepala, NamaJalur};
use serde::{Deserialize, Serialize};

use super::rekening::uraian_tampil;
use super::{anggaran, nama_tahun, pergeseran, ruang_kerja};
use crate::models::ruang_kerja::{Isi, IsiItem};

type Hasil<T> = Result<T, String>;
pub type Bulanan = [f64; 12];

fn e(x: impl ToString) -> String {
    x.to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Item {
    pub id: i64,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    /// Mis. "Orang / Hari x Kali"
    pub satuan: String,
    /// Hasil kali semua koefisien
    pub volume: f64,
    /// Sudah termasuk PPN
    pub harga: f64,
    /// Belanja setahun seperti gaji dan langganan: volumenya boleh pecahan karena yang
    /// direncanakan sebenarnya nilainya
    pub setahun: bool,
    /// Volume tiap bulan
    pub bulan: Bulanan,
}

impl Item {
    fn dari_isi(i: &IsiItem) -> Item {
        let satuan: Vec<&str> = [Some(i.satuan.as_str()), i.satuan2.as_deref(), i.satuan3.as_deref(), i.satuan4.as_deref()]
            .into_iter()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .collect();
        let volume = i.volume * i.koef2.unwrap_or(1.0) * i.koef3.unwrap_or(1.0) * i.koef4.unwrap_or(1.0);
        Item {
            id: i.id,
            uraian: i.uraian.clone(),
            spesifikasi: i.spesifikasi.clone(),
            setahun: satuan.iter().any(|s| s.trim().eq_ignore_ascii_case("tahun")),
            satuan: satuan.join(" x "),
            volume,
            harga: i.harga * (1.0 + i.ppn / 100.0),
            bulan: [0.0; 12],
        }
    }

    /// Beda di bawah satu rupiah hanya sisa pecahan
    fn sesuai(&self) -> bool {
        let sisa = self.volume - self.bulan.iter().sum::<f64>();
        sisa.abs() < 1e-6 || (self.setahun && (sisa * self.harga).abs() < 1.0)
    }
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
    #[serde(default)]
    pub item: Vec<Item>,
    /// Nominal dan volume semua itemnya sudah habis dibagi, tidak kurang dan tidak lebih
    #[serde(default)]
    pub sesuai: bool,
}

impl Baris {
    fn terbagi(&self) -> f64 {
        self.bulan.iter().sum()
    }
    /// Positif berarti masih ada yang belum dibagi
    fn selisih(&self) -> f64 {
        self.anggaran - self.terbagi()
    }

    /// Hitung nominal tiap bulan dari volume itemnya. Pembulatannya kumulatif, jadi jumlahnya
    /// tidak meleset dari anggaran begitu semua volume habis dibagi.
    fn hitung(&mut self) {
        let (mut jumlah, mut sebelum) = (0.0, 0.0);
        for (b, n) in self.nilai_item().iter().enumerate() {
            jumlah += n;
            let kini = f64::round(jumlah);
            self.bulan[b] = kini - sebelum;
            sebelum = kini;
        }
        if self.item.iter().all(Item::sesuai) {
            if let Some(akhir) = self.bulan.iter().rposition(|n| *n > 0.0) {
                self.bulan[akhir] += self.selisih();
            }
        }
    }

    fn nilai_item(&self) -> Bulanan {
        let mut nilai = [0.0; 12];
        for i in &self.item {
            nilai.iter_mut().zip(i.bulan).for_each(|(n, v)| *n += v * i.harga);
        }
        nilai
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
    match pergeseran::asal(conn, anggaran_id)?.filter(|p| p.sampai_item) {
        Some(p) => {
            let isi = ruang_kerja::dari_json(&anggaran::get_penetapan_json(conn, p.id)?)?;
            Ok((Dasar { nama: p.nama, penetapan_id: Some(p.id), tanggal: p.dasar.tanggal }, isi))
        }
        None => {
            let isi = ruang_kerja::isi_utama(conn, anggaran_id)?;
            Ok((Dasar { nama: "Anggaran utama".into(), penetapan_id: None, tanggal: None }, isi))
        }
    }
}

fn susun_sub(isi: &Isi) -> Vec<Sub> {
    let mut sub: Vec<Sub> = Vec::new();
    for s in &isi.sub_kegiatan {
        // Rekening yang sama bisa muncul lebih dari sekali di satu sub kegiatan
        let mut rekening: BTreeMap<&str, (&str, Vec<Item>)> = BTreeMap::new();
        for r in &s.rekening {
            let item = r.pengelompokan.iter().flat_map(|p| &p.keterangan).flat_map(|k| &k.item);
            rekening
                .entry(&r.kode)
                .or_insert((&r.uraian, Vec::new()))
                .1
                .extend(item.map(Item::dari_isi).filter(|i| i.volume > 0.0 && i.harga > 0.0));
        }
        let rekening = rekening
            .into_iter()
            .map(|(kode, (uraian, item))| Baris {
                uraian: uraian_tampil(kode, uraian.to_string()),
                kode: kode.to_string(),
                anggaran: item.iter().map(|i| i.volume * i.harga).sum::<f64>().round(),
                bulan: [0.0; 12],
                semula: None,
                item,
                sesuai: false,
            })
            .filter(|b| b.anggaran > 0.0)
            .collect();
        sub.push(Sub { kode: s.kode.clone(), uraian: s.uraian.clone(), rekening });
    }
    sub.sort_by(|a, b| a.kode.cmp(&b.kode));
    sub
}

fn baca_volume(conn: &Connection, anggaran_id: i64) -> rusqlite::Result<HashMap<i64, Bulanan>> {
    let mut hasil: HashMap<i64, Bulanan> = HashMap::new();
    let mut stmt = conn.prepare("SELECT item_id, bulan, volume FROM anggaran_kas_item WHERE anggaran_id = ?1")?;
    let mut rows = stmt.query([anggaran_id])?;
    while let Some(r) = rows.next()? {
        let bulan: usize = r.get(1)?;
        hasil.entry(r.get(0)?).or_default()[bulan - 1] = r.get(2)?;
    }
    Ok(hasil)
}

/// Rekening yang masih punya rencana kas tetapi sudah hilang dari dasarnya tetap ditampilkan
/// dengan anggaran 0, supaya kasnya terlihat harus dipindahkan.
fn baris_ada<'a>(conn: &Connection, tahun: i64, sub: &'a mut Vec<Sub>, (kode_sub, kode): &Kunci) -> Hasil<&'a mut Baris> {
    let nama = |sql: &str, kode: &str| -> Hasil<String> {
        Ok(conn.query_row(sql, params![kode, tahun], |r| r.get(0)).optional().map_err(e)?.unwrap_or_default())
    };
    let i = match sub.iter().position(|s| s.kode == *kode_sub) {
        Some(i) => i,
        None => {
            let uraian = nama(
                &format!("SELECT {} FROM master_sub_kegiatan m WHERE kode = ?1 ORDER BY aktif DESC, id LIMIT 1", nama_tahun::uraian("master_sub_kegiatan", "m", "?2")),
                kode_sub,
            )?;
            sub.push(Sub { kode: kode_sub.clone(), uraian, rekening: Vec::new() });
            sub.sort_by(|a, b| a.kode.cmp(&b.kode));
            sub.iter().position(|s| s.kode == *kode_sub).ok_or("Sub kegiatan tidak ditemukan")?
        }
    };
    let rekening = &mut sub[i].rekening;
    let j = match rekening.iter().position(|b| b.kode == *kode) {
        Some(j) => j,
        None => {
            let uraian = uraian_tampil(kode, nama(&format!("SELECT {} FROM rekening r WHERE kode = ?1", nama_tahun::uraian("rekening", "r", "?2")), kode)?);
            rekening.push(Baris { kode: kode.clone(), uraian, anggaran: 0.0, bulan: [0.0; 12], semula: None, item: Vec::new(), sesuai: false });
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
    let (dasar, isi) = isi_dasar(conn, anggaran_id)?;
    let mut sub = susun_sub(&isi);
    let rencana = baca_rencana(conn, anggaran_id).map_err(e)?;
    for (kunci, bulan) in &rencana {
        baris_ada(conn, tahun, &mut sub, kunci)?.bulan = *bulan;
    }
    let volume = baca_volume(conn, anggaran_id).map_err(e)?;
    let catatan = baca_catatan(conn, anggaran_id)?;
    let sudah_dicatat =
        catatan.first().is_some_and(|(_, penetapan, isi)| Some(*penetapan) == dasar.penetapan_id && *isi == rencana);
    let pembanding = catatan.iter().find(|(_, _, isi)| *isi != rencana);
    if let Some((_, _, isi)) = pembanding {
        for kunci in isi.keys() {
            baris_ada(conn, tahun, &mut sub, kunci)?;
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
        for b in &mut s.rekening {
            for i in &mut b.item {
                i.bulan = volume.get(&i.id).copied().unwrap_or_default();
            }
            // Rencana yang baru sampai rekening, atau yang itemnya diganti baru, dibaca sebagai
            // volume menurut perbandingan nominal bulannya
            if b.terbagi() > 0.0 && b.item.iter().all(|i| i.bulan == [0.0; 12]) {
                for i in &mut b.item {
                    i.bulan = bagi_volume(i.volume, &b.bulan, i.setahun);
                }
            }
            b.sesuai = b.selisih() == 0.0 && b.item.iter().all(Item::sesuai);
        }
    }
    sub.retain(|s| !s.rekening.is_empty());
    Ok(AnggaranKas { tahun, dasar, sub, catatan: catatan.into_iter().map(|c| c.0).collect(), sudah_dicatat, nama_semula })
}

// ── Pembagian ────────────────────────────────────────────────────────────────

/// Bagi menurut bobot tiap bulan dengan pembulatan kumulatif, sehingga sisanya tersebar dan
/// jumlahnya selalu tepat. `bulatkan` false untuk volume yang boleh pecahan.
fn bagi(jumlah: f64, bobot: &Bulanan, bulatkan: bool) -> Bulanan {
    let mut hasil = [0.0; 12];
    let total: f64 = bobot.iter().sum();
    let Some(akhir) = bobot.iter().rposition(|b| *b > 0.0) else { return hasil };
    let (mut kumulatif, mut sebelum) = (0.0, 0.0);
    for b in 0..=akhir {
        kumulatif += bobot[b];
        let mut kini = jumlah * kumulatif / total;
        if bulatkan {
            kini = kini.round().min(jumlah);
        }
        if b == akhir {
            kini = jumlah;
        }
        hasil[b] = kini - sebelum;
        sebelum = kini;
    }
    hasil
}

/// Satu rim atau satu kali kegiatan tidak bisa dipecah, jadi volume dibagi bulat
fn bagi_volume(volume: f64, bobot: &Bulanan, setahun: bool) -> Bulanan {
    bagi(volume, bobot, !setahun)
}

/// Isi ulang bulan `mulai` dan sesudahnya supaya jumlah setahun menjadi `sasaran`. Kalau yang
/// sudah lewat melebihi sasaran, sisanya nol dan kelebihannya tetap terlihat.
fn isi_sisa(bulan: &mut Bulanan, mulai: usize, sasaran: f64, bobot: &Bulanan, bulatkan: bool) {
    let mut sisa = [0.0; 12];
    sisa[mulai..].copy_from_slice(&bobot[mulai..]);
    if sisa.iter().sum::<f64>() <= 0.0 {
        sisa[mulai..].fill(1.0);
    }
    let lewat: f64 = bulan[..mulai].iter().sum();
    let baru = bagi((sasaran - lewat).max(0.0), &sisa, bulatkan);
    bulan[mulai..].copy_from_slice(&baru[mulai..]);
}

/// Samakan rencana dengan anggarannya hanya dengan mengubah bulan `mulai` (0-11) dan sesudahnya,
/// karena bulan sebelumnya sudah berjalan. Nominal bulan yang lewat juga tetap, walaupun
/// harganya berubah.
fn sesuaikan_baris(b: &mut Baris, mulai: usize) {
    for i in b.item.iter_mut().filter(|i| !i.sesuai()) {
        let semula = i.bulan;
        isi_sisa(&mut i.bulan, mulai, i.volume, &semula, !i.setahun);
    }
    let mut bobot = b.nilai_item();
    if bobot[mulai..].iter().sum::<f64>() <= 0.0 {
        bobot = b.bulan;
    }
    isi_sisa(&mut b.bulan, mulai, b.anggaran, &bobot, true);
}

// ── Tulis ────────────────────────────────────────────────────────────────────

fn tulis(conn: &Connection, anggaran_id: i64, sub: &str, b: &Baris) -> Hasil<()> {
    let kunci = params![anggaran_id, sub, b.kode];
    for tabel in ["anggaran_kas", "anggaran_kas_item"] {
        conn.execute(
            &format!("DELETE FROM {tabel} WHERE anggaran_id = ?1 AND kode_sub_kegiatan = ?2 AND kode_rekening = ?3"),
            kunci,
        )
        .map_err(e)?;
    }
    for (i, n) in b.bulan.iter().enumerate().filter(|(_, n)| **n > 0.0) {
        conn.execute(
            "INSERT INTO anggaran_kas (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![anggaran_id, sub, b.kode, i as i64 + 1, n],
        )
        .map_err(e)?;
    }
    for item in &b.item {
        for (i, v) in item.bulan.iter().enumerate().filter(|(_, v)| **v > 0.0) {
            conn.execute(
                "INSERT INTO anggaran_kas_item (anggaran_id, item_id, bulan, volume, kode_sub_kegiatan, kode_rekening)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![anggaran_id, item.id, i as i64 + 1, v, sub, b.kode],
            )
            .map_err(e)?;
        }
    }
    Ok(())
}

/// Simpan volume satu item dan kembalikan rekeningnya yang sudah dihitung ulang.
pub fn simpan_item(conn: &Connection, anggaran_id: i64, item_id: i64, bulan: &Bulanan) -> Hasil<Baris> {
    if bulan.iter().any(|n| !n.is_finite() || *n < 0.0) {
        return Err("Volume anggaran kas tidak boleh minus".into());
    }
    let mut hasil = None;
    ubah(conn, anggaran_id, |_, b| {
        let Some(i) = b.item.iter_mut().find(|i| i.id == item_id) else { return false };
        i.bulan = *bulan;
        b.hitung();
        b.sesuai = b.selisih() == 0.0 && b.item.iter().all(Item::sesuai);
        hasil = Some(b.clone());
        true
    })?;
    hasil.ok_or_else(|| "Item ini sudah tidak ada di anggaran yang berlaku".into())
}

/// Ubah baris yang dipilih `hitung` (mengembalikan true bila berubah), dan tulis sekaligus.
fn ubah(conn: &Connection, anggaran_id: i64, mut hitung: impl FnMut(&str, &mut Baris) -> bool) -> Hasil<usize> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let mut n = 0;
    for mut s in baca(&tx, anggaran_id)?.sub {
        for b in &mut s.rekening {
            if hitung(&s.kode, b) {
                tulis(&tx, anggaran_id, &s.kode, b)?;
                n += 1;
            }
        }
    }
    tx.commit().map_err(e)?;
    Ok(n)
}

fn bagi_baris(b: &mut Baris, bobot: &Bulanan) {
    for i in &mut b.item {
        i.bulan = bagi_volume(i.volume, bobot, i.setahun);
    }
    b.hitung();
}

/// Bagi volume tiap item ke bulan yang dipilih (1-12), mengganti isian sebelumnya. Tanpa `kode_rekening`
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
            bagi_baris(b, &bobot);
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
            bagi_baris(b, &bobot);
        }
        kosong
    })
}

pub fn sesuaikan(conn: &Connection, anggaran_id: i64, mulai: usize) -> Hasil<usize> {
    if !(1..=12).contains(&mulai) {
        return Err("Bulan tidak dikenal".into());
    }
    ubah(conn, anggaran_id, |_, b| {
        let berubah = !b.sesuai;
        if berubah {
            sesuaikan_baris(b, mulai - 1);
        }
        berubah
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
    let beda = kas.sub.iter().flat_map(|s| &s.rekening).filter(|b| !b.sesuai).count();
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

/// Baris nama program dan kegiatan di atas sub kegiatan, tanpa angka supaya tidak ikut terjumlah
fn isi_jalur(l: &mut Worksheet, r: &mut u32, kepala: Vec<Kepala>, kolom: u16, f: &Format) -> Result<(), XlsxError> {
    for k in kepala {
        isi_baris(l, *r, &[&k.kode, &k.nama], &[], f, f)?;
        for i in 2..kolom {
            l.write_blank(*r, i, f)?;
        }
        *r += 1;
    }
    Ok(())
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
    susun_buku(&kas, &super::jalur::baca(conn, kas.tahun)?).and_then(|mut b| b.save(path)).map_err(e)
}

fn susun_buku(kas: &AnggaranKas, jalur: &NamaJalur) -> Result<Workbook, XlsxError> {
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
    let mut sebelum = None;
    for s in &kas.sub {
        isi_jalur(l, &mut r, jalur.kepala(&s.kode, sebelum), 16, &g.teks_tebal)?;
        sebelum = Some(s.kode.as_str());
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

    // Dua baris per item: volumenya, lalu nilainya
    let l = buku.add_worksheet().set_name("Per Item")?;
    let mut r = kepala(l, &g, &judul("RENCANA PENARIKAN DANA PER ITEM"),
        &[("Kode Rekening", 20.0), ("Uraian", 45.0), ("Satuan", 14.0), ("", 9.0), ("Harga Satuan", 15.0), ("Jumlah", 17.0)], &["Belum dibagi"])?;
    let volume = garis().set_num_format("#,##0.##");
    let mut sebelum = None;
    for s in &kas.sub {
        isi_jalur(l, &mut r, jalur.kepala(&s.kode, sebelum), 19, &g.teks_tebal)?;
        sebelum = Some(s.kode.as_str());
        isi_baris(l, r, &[&s.kode, &s.uraian, "", ""], &[], &g.teks_tebal, &g.angka_tebal)?;
        for k in 4..19 {
            l.write_blank(r, k, &g.teks)?;
        }
        r += 1;
        for b in &s.rekening {
            isi_baris(l, r, &[&b.kode, &b.uraian, "", ""], &[], &g.teks_tebal, &g.angka_tebal)?;
            l.write_blank(r, 4, &g.teks)?;
            for (k, n) in nilai(b.anggaran, &b.bulan).into_iter().chain([b.selisih()]).enumerate() {
                l.write_with_format(r, 5 + k as u16, n, &g.angka_tebal)?;
            }
            r += 1;
            for i in &b.item {
                let nama = match i.spesifikasi.as_deref().filter(|s| !s.trim().is_empty()) {
                    Some(s) => format!("{} ({s})", i.uraian),
                    None => i.uraian.clone(),
                };
                let sisa = if i.sesuai() { 0.0 } else { i.volume - i.bulan.iter().sum::<f64>() };
                for (jenis, kali, format) in [("Volume", 1.0, &volume), ("Nilai", i.harga, &g.angka)] {
                    // Volume belanja setahun berupa pecahan nilainya, jadi tidak ditulis per bulan
                    if jenis == "Volume" && i.setahun {
                        continue;
                    }
                    isi_baris(l, r, &["", &nama, &i.satuan, jenis], &[i.harga], &g.teks, &g.angka)?;
                    let isi = i.bulan.map(|v| v * kali);
                    for (k, n) in nilai(i.volume * kali, &isi).into_iter().chain([sisa * kali]).enumerate() {
                        l.write_with_format(r, 5 + k as u16, n, format)?;
                    }
                    r += 1;
                }
            }
        }
    }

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
                (1, 1, 'a', 'bh', 10, 100000), (2, 2, 'b', 'bh', 12, 50000), (3, 3, 'g', 'Tahun', 1, 7000000);"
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

    fn item(id: i64, volume: f64, harga: f64, bulan: Bulanan) -> Item {
        Item { id, uraian: "".into(), spesifikasi: None, satuan: "bh".into(), volume, harga, setahun: false, bulan }
    }

    #[test]
    fn volume_dibagi_bulat_dan_tepat() {
        let semua = [1.0; 12];
        let h = bagi_volume(1.0, &semua, false);
        assert_eq!((h[5], h.iter().sum::<f64>()), (1.0, 1.0));
        assert_eq!(bagi_volume(36.0, &semua, false), [3.0; 12]);
        let mut triwulan = [0.0; 12];
        [2, 5, 8, 11].iter().for_each(|b| triwulan[*b] = 1.0);
        let h = bagi_volume(10.0, &triwulan, false);
        assert_eq!((h[2], h[5], h[8], h[11]), (3.0, 2.0, 3.0, 2.0));
        let h = bagi_volume(12.5, &semua, false);
        assert_eq!(h.iter().sum::<f64>(), 12.5);
        assert!(h.iter().all(|v| *v >= 0.0));
        // Belanja setahun boleh pecahan
        assert_eq!(bagi_volume(1.0, &semua, true)[0], 1.0 / 12.0);
    }

    #[test]
    fn penyesuaian_tidak_menyentuh_bulan_yang_lewat() {
        // Volume tetap, harganya naik: yang sudah lewat tetap memakai harga lama
        let mut b = Baris {
            kode: "".into(), uraian: "".into(), anggaran: 1200.0, bulan: [0.0; 12], semula: None,
            item: vec![item(1, 12.0, 100.0, [1.0; 12])], sesuai: false,
        };
        b.hitung();
        assert_eq!(b.bulan, [100.0; 12]);
        b.item[0].harga = 130.0;
        b.anggaran = 1560.0;
        sesuaikan_baris(&mut b, 9);
        assert_eq!((b.bulan[8], b.bulan[9], b.selisih()), (100.0, 220.0, 0.0));
        // Volume berkurang di bawah yang sudah lewat: kelebihannya tetap terlihat
        b.item[0].volume = 6.0;
        b.anggaran = 780.0;
        sesuaikan_baris(&mut b, 9);
        assert_eq!((b.item[0].bulan.iter().sum::<f64>(), b.selisih()), (9.0, -120.0));
        assert!(!b.item[0].sesuai());
    }

    #[test]
    fn isi_otomatis_memakai_rencana_gaji_dan_tidak_menimpa() {
        let conn = db();
        bagi_rata(&conn, 1, SUB, Some(A), &[3, 9]).unwrap();
        let mut gaji = [500.0; 12];
        gaji[2] = 1000.0;
        gaji[5] = 1000.0;
        assert_eq!(isi_kosong(&conn, 1, &HashMap::from([(GAJI.to_string(), gaji)])).unwrap(), 2);
        assert_eq!((baris(&conn, A).bulan[2], baris(&conn, A).item[0].bulan[2]), (500_000.0, 5.0));
        assert_eq!((baris(&conn, GAJI).bulan[0], baris(&conn, GAJI).bulan[2]), (500_000.0, 1_000_000.0));
        assert_eq!(baris(&conn, B).bulan, [50_000.0; 12]);
        assert!(baca(&conn, 1).unwrap().sub.iter().flat_map(|s| &s.rekening).all(|b| b.sesuai));
        assert_eq!(isi_kosong(&conn, 1, &HashMap::new()).unwrap(), 0);
        assert!(bagi_rata(&conn, 1, SUB, None, &[]).is_err());
        assert!(bagi_rata(&conn, 1, SUB, None, &[0]).is_err());
    }

    #[test]
    fn volume_item_menentukan_nominal_rekening() {
        let conn = db();
        conn.execute("INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, koef2, satuan2, harga, ppn) VALUES (4, 1, 'c', 'Orang', 3, 2, 'Hari', 333, 11)", []).unwrap();
        let mut v = [0.0; 12];
        v[1] = 10.0;
        let b = simpan_item(&conn, 1, 1, &v).unwrap();
        assert_eq!((b.anggaran, b.bulan[1], b.selisih(), b.sesuai), (1_002_218.0, 1_000_000.0, 2_218.0, false));
        assert_eq!((b.item[1].satuan.as_str(), b.item[1].volume), ("Orang x Hari", 6.0));
        let mut v = [0.0; 12];
        (v[3], v[4]) = (1.0, 5.0);
        let b = simpan_item(&conn, 1, 4, &v).unwrap();
        assert!(b.sesuai);
        assert_eq!((b.bulan[3], b.bulan[4]), (370.0, 1_848.0));
        assert_eq!(baris(&conn, A), b);
        assert!(simpan_item(&conn, 1, 4, &[-1.0; 12]).is_err());
        assert!(simpan_item(&conn, 1, 99, &[0.0; 12]).is_err());
    }

    #[test]
    fn rencana_lama_tanpa_item_dibaca_sebagai_volume() {
        let conn = db();
        conn.execute_batch(&format!("INSERT INTO anggaran_kas VALUES (1, '{SUB}', '{A}', 2, 700000), (1, '{SUB}', '{A}', 5, 300000);")).unwrap();
        let b = baris(&conn, A);
        assert_eq!((b.item[0].bulan[1], b.item[0].bulan[4], b.sesuai), (7.0, 3.0, true));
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
        conn.execute_batch("UPDATE rincian_item SET volume = 13 WHERE id = 1; UPDATE rincian_item SET volume = 6 WHERE id = 2;").unwrap();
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
        assert_eq!(buku.sheet_names(), ["Anggaran Kas SKPD", "Per Rekening", "Per Item", "Perubahan"]);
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
