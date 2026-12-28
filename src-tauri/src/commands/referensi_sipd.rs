//! Impor data referensi dari tombol "Unduh Excel" di SIPD: Nomenklatur, Akun, Sumber Dana, dan
//! Daftar Satuan. Jenis berkas dikenali dari judul kolomnya.
//!
//! Data yang sudah ada tidak pernah dihapus atau berganti id, dan namanya hanya diganti bila
//! diminta, dan hanya untuk tahun yang sedang dikerjakan (lihat `nama_tahun`). Definisi operasional tidak disimpan karena di SIPD isinya hanya mengulang nama.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use calamine::{open_workbook, Data, Range, Reader, Xlsx};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use super::impor_rincian::singkatan;
use super::nama_tahun;
use super::nomenklatur::{self, kunci_kode, kunci_uraian, rapikan, Perbedaan};
use super::realisasi_fisik::{pengaturan, simpan_pengaturan};
use super::rekening::{belum_bernama, kode_sah};

type Hasil<T> = Result<T, String>;

fn e(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const SATUAN_BAWAAN: &str = include_str!("../data/satuan.txt");
const KUNCI_SATUAN: &str = "daftar_satuan";

// ── Baca berkas ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Jenis {
    Nomenklatur,
    Akun,
    SumberDana,
    Satuan,
}

#[derive(Debug)]
struct Berkas {
    jenis: Jenis,
    /// Tahun di judul. Daftar satuan tidak menyebut tahun.
    tahun: Option<i64>,
    /// Isi kolom yang diperlukan, urut menurut `kolom_jenis`
    baris: Vec<Vec<String>>,
}

/// Judul kolom yang diperlukan. Kolom pertama selalu kode atau nama yang wajib terisi.
fn kolom_jenis(jenis: Jenis) -> &'static [&'static str] {
    match jenis {
        Jenis::Nomenklatur => &["Kode", "Sub Kegiatan", "Program", "Kegiatan", "Kinerja", "Indikator", "Satuan"],
        Jenis::Akun => &["Kode", "Nama Akun"],
        Jenis::SumberDana => &["Kode", "Nama Sumber Dana"],
        Jenis::Satuan => &["Nama Satuan"],
    }
}

fn baca(path: &str) -> Hasil<Berkas> {
    let mut buku: Xlsx<_> =
        open_workbook(path).map_err(|_| "Tidak bisa dibuka. Pakai hasil \"Unduh Excel\" (.xlsx) dari SIPD".to_string())?;
    let lembar = buku.worksheets().into_iter().map(|(_, r)| r).find(|r| !r.is_empty()).ok_or("Berkas kosong")?;
    baca_lembar(&lembar)
}

fn baca_lembar(lembar: &Range<Data>) -> Hasil<Berkas> {
    let baris: Vec<Vec<String>> =
        lembar.rows().map(|b| b.iter().map(|s| rapikan(&s.to_string())).collect()).collect();
    let letak = |judul: &[String], jenis: Jenis| -> Option<Vec<usize>> {
        kolom_jenis(jenis).iter().map(|k| judul.iter().position(|j| j.eq_ignore_ascii_case(k))).collect()
    };
    let (kepala, jenis, kolom) = baris
        .iter()
        .take(20)
        .enumerate()
        .find_map(|(i, b)| {
            [Jenis::Nomenklatur, Jenis::Akun, Jenis::SumberDana, Jenis::Satuan]
                .into_iter()
                .find_map(|jenis| Some((i, jenis, letak(b, jenis)?)))
        })
        .ok_or(
            "Bukan unduhan Nomenklatur, Akun, Sumber Dana, atau Daftar Satuan dari SIPD. \
             Berkas standar harga diimpor di Database SHS",
        )?;
    let tahun = baris[..kepala].iter().flatten().find_map(|s| {
        let (_, sisa) = s.split_once("Tahun ")?;
        sisa.split_whitespace().next()?.parse().ok()
    });

    let mut isi: Vec<Vec<String>> = Vec::new();
    let mut sudah = HashSet::new();
    for (i, b) in baris.iter().enumerate().skip(kepala + 1) {
        let isian: Vec<String> = kolom.iter().map(|k| b.get(*k).cloned().unwrap_or_default()).collect();
        if isian.iter().all(String::is_empty) {
            continue;
        }
        let sah = match jenis {
            Jenis::Nomenklatur => nomenklatur::uraikan_kode(&isian[0]).is_some() && isian[1..4].iter().all(|s| !s.is_empty()),
            Jenis::Akun | Jenis::SumberDana => kode_sah(&isian[0]) && !isian[1].is_empty(),
            Jenis::Satuan => !isian[0].is_empty(),
        };
        if !sah {
            return Err(format!("Baris {} tidak dikenali: \"{}\"", i + 1, isian[..isian.len().min(2)].join(" ")));
        }
        if sudah.insert(isian[0].clone()) {
            isi.push(isian);
        }
    }
    if isi.is_empty() {
        return Err("Tidak ada isinya".into());
    }
    Ok(Berkas { jenis, tahun, baris: isi })
}

// ── Terapkan ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Opsi {
    pub path: String,
    /// Ganti isian yang berbeda dengan isi berkas
    #[serde(default)]
    pub timpa: bool,
    /// Ikutkan yang biasanya tidak dipakai: sub kegiatan otonomi khusus, atau akun selain belanja
    #[serde(default)]
    pub semua: bool,
    /// Id sumber dana lama ke kodenya di berkas. Null berarti dibiarkan. Yang tidak disebut
    /// memakai usulan pertama.
    #[serde(default)]
    pub pasangan: HashMap<i64, Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calon {
    pub kode: String,
    pub nama: String,
    /// Nama akunnya, untuk membedakan dua sumber dana yang bernama sama
    pub akun: String,
}

/// Sumber dana yang kodenya bukan kode SIPD, beserta kemungkinan padanannya.
#[derive(Debug, Serialize)]
pub struct Pasangan {
    pub id: i64,
    pub kode: String,
    pub nama: String,
    pub calon: Vec<Calon>,
    pub pilihan: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct HasilBerkas {
    pub path: String,
    pub nama: String,
    pub galat: Option<String>,
    pub jenis: Option<Jenis>,
    pub tahun: Option<i64>,
    pub program_baru: usize,
    pub kegiatan_baru: usize,
    /// Sub kegiatan, rekening, sumber dana, atau satuan
    pub baru: usize,
    /// Kinerja atau nama yang tadinya kosong
    pub dilengkapi: usize,
    pub sama: usize,
    /// Tidak diikutkan karena `semua` tidak dipilih
    pub dilewati: usize,
    pub perbedaan: Vec<Perbedaan>,
    pub pasangan: Vec<Pasangan>,
    /// Satuan yang tidak lagi ada di daftar SIPD
    pub hilang: Vec<String>,
}

/// Hitung akibat impor tanpa mengubah database.
pub fn periksa(conn: &Connection, tahun_id: i64, berkas: &[Opsi]) -> Hasil<Vec<HasilBerkas>> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    // tx tidak di-commit, jadi semuanya dibatalkan saat keluar dari fungsi
    terapkan_semua(&tx, tahun_id, berkas)
}

/// Berkas yang tidak dikenali dilewati dan disebut di `galat`; yang lain tetap diimpor.
pub fn impor(conn: &Connection, tahun_id: i64, berkas: &[Opsi]) -> Hasil<Vec<HasilBerkas>> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let hasil = terapkan_semua(&tx, tahun_id, berkas)?;
    tx.commit().map_err(e)?;
    Ok(hasil)
}

fn terapkan_semua(conn: &Connection, tahun_id: i64, berkas: &[Opsi]) -> Hasil<Vec<HasilBerkas>> {
    berkas
        .iter()
        .map(|opsi| {
            let mut hasil = match baca(&opsi.path) {
                Ok(isi) => terapkan(conn, tahun_id, &isi, opsi)?,
                Err(galat) => HasilBerkas { galat: Some(galat), ..Default::default() },
            };
            hasil.path = opsi.path.clone();
            hasil.nama = Path::new(&opsi.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Ok(hasil)
        })
        .collect()
}

fn terapkan(conn: &Connection, tahun_id: i64, berkas: &Berkas, opsi: &Opsi) -> Hasil<HasilBerkas> {
    let tahun = nama_tahun::dari_tahun_id(conn, tahun_id).map_err(e)?;
    let mut hasil = HasilBerkas { jenis: Some(berkas.jenis), tahun: berkas.tahun, ..Default::default() };
    match berkas.jenis {
        Jenis::Nomenklatur => terapkan_nomenklatur(conn, tahun, berkas, opsi, &mut hasil)?,
        Jenis::Akun => terapkan_akun(conn, tahun, berkas, opsi, &mut hasil).map_err(e)?,
        Jenis::SumberDana => terapkan_sumber_dana(conn, tahun_id, berkas, opsi, &mut hasil)?,
        Jenis::Satuan => terapkan_satuan(conn, berkas, &mut hasil)?,
    }
    Ok(hasil)
}

fn terapkan_nomenklatur(conn: &Connection, tahun: i64, berkas: &Berkas, opsi: &Opsi, hasil: &mut HasilBerkas) -> Hasil<()> {
    let mut sub = Vec::new();
    for b in &berkas.baris {
        // Kewenangan 1 provinsi dan 2 kabupaten/kota. Selebihnya kegiatan otonomi khusus,
        // misalnya 3 dan 4 untuk Papua dan 7 untuk Aceh.
        let kewenangan = b[0].split('.').nth(3).unwrap_or_default();
        if !opsi.semua && !matches!(kewenangan, "1" | "2") {
            hasil.dilewati += 1;
            continue;
        }
        sub.push(b.as_slice());
    }
    let h = nomenklatur::impor_baris_sipd(conn, tahun, &sub, opsi.timpa)?;
    hasil.program_baru = h.program_baru;
    hasil.kegiatan_baru = h.kegiatan_baru;
    hasil.baru = h.sub_kegiatan_baru;
    hasil.dilengkapi = h.dilengkapi;
    hasil.sama = h.sama;
    hasil.perbedaan = h.perbedaan;
    Ok(())
}

fn terapkan_akun(conn: &Connection, tahun: i64, berkas: &Berkas, opsi: &Opsi, hasil: &mut HasilBerkas) -> rusqlite::Result<()> {
    let mut lama = HashMap::<String, Vec<(i64, String, String)>>::new();
    let mut baca = conn.prepare(&format!("SELECT r.id, r.kode, {} FROM rekening r", nama_tahun::uraian("rekening", "r", "?1")))?;
    for b in baca.query_map([tahun], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)))? {
        let b = b?;
        lama.entry(kunci_kode(&b.1)).or_default().push(b);
    }
    let mut tambah = conn.prepare("INSERT INTO rekening (kode, uraian, level) VALUES (?1, ?2, ?3)")?;
    let ganti = |id: i64, nama: &str| nama_tahun::ubah(conn, "rekening", id, tahun, "uraian", nama);
    for b in &berkas.baris {
        let (kode, nama) = (&b[0], &b[1]);
        if !opsi.semua && !kode.starts_with('5') {
            hasil.dilewati += 1;
            continue;
        }
        let Some(ada) = lama.get(&kunci_kode(kode)) else {
            tambah.execute(params![kode, nama, kode.split('.').count() as i64])?;
            hasil.baru += 1;
            continue;
        };
        for (id, kode, uraian) in ada {
            if belum_bernama(kode, uraian) {
                ganti(*id, nama)?;
                hasil.dilengkapi += 1;
            } else if kunci_uraian(uraian) == kunci_uraian(nama) {
                hasil.sama += 1;
            } else {
                hasil.perbedaan.push(Perbedaan {
                    kode: kode.clone(), kolom: "nama".into(), lama: uraian.clone(), baru: nama.clone(),
                });
                if opsi.timpa {
                    ganti(*id, nama)?;
                }
            }
        }
    }
    Ok(())
}

fn terapkan_sumber_dana(conn: &Connection, tahun_id: i64, berkas: &Berkas, opsi: &Opsi, hasil: &mut HasilBerkas) -> Hasil<()> {
    let lama: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, kode, nama FROM sumber_dana WHERE tahun_anggaran_id = ?1 ORDER BY id")
        .and_then(|mut s| s.query_map([tahun_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
        .map_err(e)?;
    let nama_berkas: HashMap<String, &str> = berkas.baris.iter().map(|b| (kunci_kode(&b[0]), b[1].as_str())).collect();
    let ganti = |id: i64, kode: &str, nama: &str| {
        conn.execute("UPDATE sumber_dana SET kode = ?1, nama = ?2 WHERE id = ?3", params![kode, nama, id]).map_err(e)
    };

    // Yang kodenya sudah kode SIPD
    let mut terpakai = HashSet::new();
    let mut belum = Vec::new();
    for (id, kode, nama) in &lama {
        let Some(baru) = nama_berkas.get(&kunci_kode(kode)) else {
            belum.push((*id, kode, nama));
            continue;
        };
        terpakai.insert(kunci_kode(kode));
        if kunci_uraian(nama) == kunci_uraian(baru) {
            hasil.sama += 1;
        } else {
            hasil.perbedaan.push(Perbedaan { kode: kode.clone(), kolom: "nama".into(), lama: nama.clone(), baru: baru.to_string() });
            if opsi.timpa {
                ganti(*id, kode, baru)?;
            }
        }
    }

    // Yang diketik sendiri atau berasal dari RKA cetakan, yang tidak memuat kodenya. Dipasangkan
    // supaya rincian yang memakainya ikut mendapat kode SIPD, bukan berdampingan dengan kembarannya.
    for (id, kode, nama) in belum {
        let dicari = [kunci_uraian(nama), kunci_uraian(singkatan(nama)), kunci_uraian(kode)];
        let calon: Vec<Calon> = berkas
            .baris
            .iter()
            .filter(|b| !terpakai.contains(&kunci_kode(&b[0])))
            .filter(|b| dicari.contains(&kunci_uraian(&b[1])) || dicari.contains(&kunci_uraian(singkatan(&b[1]))))
            .map(|b| Calon {
                kode: b[0].clone(),
                nama: b[1].clone(),
                akun: nama_berkas.get(&b[0][..1]).unwrap_or(&"").to_string(),
            })
            .collect();
        let pilihan = match opsi.pasangan.get(&id) {
            Some(p) => p.clone().filter(|k| calon.iter().any(|c| c.kode == *k)),
            None => calon.first().map(|c| c.kode.clone()),
        };
        if let Some(c) = calon.iter().find(|c| Some(&c.kode) == pilihan.as_ref()) {
            ganti(id, &c.kode, &c.nama)?;
            terpakai.insert(kunci_kode(&c.kode));
        }
        hasil.pasangan.push(Pasangan { id, kode: kode.clone(), nama: nama.clone(), calon, pilihan });
    }

    for b in berkas.baris.iter().filter(|b| !terpakai.contains(&kunci_kode(&b[0]))) {
        conn.execute("INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (?1, ?2, ?3)", params![tahun_id, b[0], b[1]])
            .map_err(e)?;
        hasil.baru += 1;
    }
    Ok(())
}

/// Satuan hanya saran isian, jadi daftarnya diganti seluruhnya.
fn terapkan_satuan(conn: &Connection, berkas: &Berkas, hasil: &mut HasilBerkas) -> Hasil<()> {
    let baru: Vec<&str> = berkas.baris.iter().map(|b| b[0].as_str()).collect();
    let lama = daftar_satuan(conn)?;
    let ada: HashSet<&str> = lama.iter().map(String::as_str).collect();
    hasil.sama = baru.iter().filter(|s| ada.contains(*s)).count();
    hasil.baru = baru.len() - hasil.sama;
    let di_berkas: HashSet<&str> = baru.iter().copied().collect();
    hasil.hilang = lama.iter().filter(|s| !di_berkas.contains(s.as_str())).cloned().collect();
    simpan_pengaturan(conn, KUNCI_SATUAN, &serde_json::to_string(&baru).map_err(e)?)
}

/// Saran satuan dari impor terakhir, atau bawaan bila belum pernah diimpor.
pub fn daftar_satuan(conn: &Connection) -> Hasil<Vec<String>> {
    match pengaturan(conn, KUNCI_SATUAN)? {
        Some(isi) => serde_json::from_str(&isi).map_err(e),
        None => Ok(SATUAN_BAWAAN.lines().map(String::from).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(bidang: &str) -> crate::commands::profil::Profil {
        crate::commands::profil::Profil { nama: "Dinas Contoh".into(), bidang_urusan: bidang.into(), ..Default::default() }
    }

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        nomenklatur::pasang_katalog_bawaan(&mut conn).unwrap();
        crate::commands::profil::simpan(&mut conn, &profil("2.13")).unwrap();
        conn.execute("INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027), (2, 2028)", []).unwrap();
        conn
    }

    fn lembar(baris: &[&[&str]]) -> Range<Data> {
        let lebar = baris.iter().map(|b| b.len()).max().unwrap() as u32;
        let mut r = Range::new((0, 0), (baris.len() as u32 - 1, lebar - 1));
        for (i, b) in baris.iter().enumerate() {
            for (j, s) in b.iter().enumerate() {
                r.set_value((i as u32, j as u32), Data::String(s.to_string()));
            }
        }
        r
    }

    fn jalankan(conn: &Connection, baris: &[&[&str]], opsi: Opsi) -> HasilBerkas {
        terapkan(conn, 1, &baca_lembar(&lembar(baris)).unwrap(), &opsi).unwrap()
    }

    fn teks(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn hitung(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    const KEPALA_NOMENKLATUR: &[&str] = &[
        "No", "Jenis Pemda", "Kode", "Urusan", "Bidang Urusan", "Program", "Kegiatan", "Sub Kegiatan", "Kinerja",
        "Indikator", "Satuan", "SPM", "Aktivitas/Layanan",
    ];

    #[test]
    fn penunjang_dinas_lain_tidak_masuk_ke_nomenklatur_bawaan() {
        let mut conn = db();
        let baris: &[&[&str]] = &[
            KEPALA_NOMENKLATUR,
            &["1", "Kab/Kota", "X.XX.01.2.01.0001", "U", "B", "P", "Kegiatan", "Sub", "K", "I", "Dokumen", "-", "Aktifitas"],
        ];
        crate::commands::profil::simpan(&mut conn, &profil("1.02")).unwrap();
        let h = jalankan(&conn, baris, Opsi::default());
        assert_eq!((h.program_baru, h.kegiatan_baru, h.baru), (1, 1, 1));
        assert_eq!(teks(&conn, "SELECT uraian FROM master_sub_kegiatan WHERE kode = '1.02.01.2.01.0001'"), "Sub");
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM master_sub_kegiatan WHERE kode LIKE '2.13.%'"), 115);

        conn.execute("DELETE FROM pengaturan", []).unwrap();
        let sel: Vec<String> = ["X.XX.01.2.01.0001", "Sub", "P", "Kegiatan", "K", "I", "Dokumen"].map(String::from).into();
        assert!(nomenklatur::impor_baris_sipd(&conn, nama_tahun::SEMUA, &[&sel], false).unwrap_err().contains("Profil OPD"));
    }

    #[test]
    fn nomenklatur_penunjang_masuk_ke_bidang_urusan_dinas() {
        let conn = db();
        let baris: &[&[&str]] = &[
            &["Kode induk: X.XX"], &["Nomenklatur RKPD Tahun 2027"], &["Kabupaten Contoh"], KEPALA_NOMENKLATUR,
            &["1", "Kab/Kota", "X.XX.01.2.01.0001", "U", "B", "PROGRAM PENUNJANG URUSAN PEMERINTAHAN DAERAH KABUPATEN/KOTA",
              "Perencanaan, Penganggaran, dan Evaluasi Kinerja Perangkat Daerah",
              "Penyusunan Dokumen Perencanaan  Perangkat Daerah", "Tersusunnya Dokumen Perencanaan Perangkat Daerah",
              "Jumlah Dokumen Perencanaan Perangkat Daerah", "Dokumen", "-", "Aktifitas"],
            &["2", "Kab/Kota", "X.XX.01.2.01.0099", "U", "B", "PROGRAM PENUNJANG URUSAN PEMERINTAHAN DAERAH KABUPATEN/KOTA",
              "Perencanaan, Penganggaran, dan Evaluasi Kinerja Perangkat Daerah", "Sub Baru", "K", "I", "Laporan", "-", "Aktifitas"],
            // Nama kegiatannya sama dengan kegiatan 2.01, tetapi bukan kegiatan itu
            &["3", "Kab/Kota", "X.XX.01.3.01.0001", "U", "B", "PROGRAM PENUNJANG URUSAN PEMERINTAHAN DAERAH KABUPATEN/KOTA",
              "Perencanaan, Penganggaran, dan Evaluasi Kinerja Perangkat Daerah", "Khusus Papua", "K", "I", "Orang", "-", "Aktifitas"],
        ];
        let h = jalankan(&conn, baris, Opsi::default());
        assert_eq!((h.jenis, h.tahun), (Some(Jenis::Nomenklatur), Some(2027)));
        assert_eq!((h.program_baru, h.kegiatan_baru, h.baru, h.sama, h.dilewati), (0, 0, 1, 1, 1));
        let beda: Vec<_> = h.perbedaan.iter().map(|p| (p.kode.as_str(), p.kolom.as_str())).collect();
        assert_eq!(beda, [("2.13.01", "uraian")]);
        assert_eq!(teks(&conn, "SELECT satuan FROM master_sub_kegiatan WHERE kode = '2.13.01.2.01.0099'"), "Laporan");
        // Sub kegiatan yang tidak ada di berkas dibiarkan
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM master_sub_kegiatan"), 116);

        let h = jalankan(&conn, baris, Opsi { semua: true, timpa: true, ..Default::default() });
        assert_eq!((h.kegiatan_baru, h.baru, h.dilewati), (1, 1, 0));
        let jalur = crate::commands::jalur::baca(&conn, 2027).unwrap();
        assert_eq!(jalur.kegiatan["2.13.1.2.1"],
            "Perencanaan, Penganggaran, dan Evaluasi Kinerja Perangkat Daerah");
        assert_eq!(jalur.program["2.13.1"],
            "PROGRAM PENUNJANG URUSAN PEMERINTAHAN DAERAH KABUPATEN/KOTA");
    }

    const AKUN: &[&[&str]] = &[
        &["Referensi Akun Tahun 2027"], &["Kabupaten Contoh"],
        &["No", "Kode", "Level", "Nama Akun", "Definisi Operasional", "Keterangan"],
        &["1", "4.1.01", "Jenis", "Pajak Daerah", "", "Pendapatan"],
        &["2", "5.1.02.01.001.00024", "Sub Rincian Objek", "Nama dari SIPD", "", "Belanja"],
        &["3", "5.1.02.01.001.99998", "Sub Rincian Objek", "Belanja Baru", "", "Belanja"],
        &["4", "5.1.02.01.001.99999", "Sub Rincian Objek", "Belanja Tadinya Kosong", "", "Belanja"],
    ];

    #[test]
    fn akun_melengkapi_tanpa_mengganti_nama_dan_id() {
        let conn = db();
        conn.execute("INSERT INTO rekening (id, kode, uraian, level) VALUES (9001, '5.1.02.01.001.99999', '5.1.02.01.001.99999', 6)", []).unwrap();
        let h = jalankan(&conn, AKUN, Opsi::default());
        assert_eq!((h.baru, h.dilengkapi, h.dilewati, h.perbedaan.len()), (1, 1, 1, 1));
        assert_eq!(teks(&conn, "SELECT uraian FROM rekening WHERE id = 9001"), "Belanja Tadinya Kosong");
        let nama = "SELECT uraian FROM rekening WHERE kode = '5.1.02.01.001.00024'";
        assert_eq!(teks(&conn, nama), "Belanja Alat/Bahan untuk Kegiatan Kantor-Alat Tulis Kantor");

        let h = jalankan(&conn, AKUN, Opsi { timpa: true, semua: true, ..Default::default() });
        assert_eq!((h.baru, h.dilewati), (1, 0));
        let kamus = crate::commands::rekening::Kamus::muat(&conn, 2027).unwrap();
        assert_eq!(kamus.nama("5.1.02.01.001.00024"), Some("Nama dari SIPD"));
    }

    const DANA: &[&[&str]] = &[
        &["Referensi Sumber Dana Tahun 2027"], &["Kabupaten Contoh"],
        &["No", "Kode", "Level", "Nama Sumber Dana", "Definisi Operasional"],
        &["1", "1", "Akun", "DANA UMUM", ""],
        &["2", "1.1.01", "Jenis", "Pajak Daerah", ""],
        &["3", "1.2.01.08", "Objek", "Dana Alokasi Umum (DAU)", ""],
        &["4", "2", "Akun", "DANA KHUSUS", ""],
        &["5", "2.2.01.08", "Objek", "Dana Alokasi Umum (DAU)", ""],
    ];

    #[test]
    fn sumber_dana_lama_mendapat_kode_sipd_dengan_id_tetap() {
        let conn = db();
        conn.execute_batch(
            "INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES
                (1, 1, 'DAU', 'Dana Alokasi Umum (DAU)'), (2, 1, 'Pajak Daerah', 'Pajak Daerah'), (3, 1, 'APBD', 'APBD'), (4, 2, 'DAU', 'DAU');",
        ).unwrap();
        let h = jalankan(&conn, DANA, Opsi::default());
        let pilihan: Vec<_> = h.pasangan.iter().map(|p| (p.id, p.calon.len(), p.pilihan.as_deref())).collect();
        assert_eq!(pilihan, [(1, 2, Some("1.2.01.08")), (2, 1, Some("1.1.01")), (3, 0, None)]);
        assert_eq!(h.pasangan[0].calon[1].akun, "DANA KHUSUS");
        assert_eq!(h.baru, 3);
        assert_eq!(teks(&conn, "SELECT kode FROM sumber_dana WHERE id = 1"), "1.2.01.08");
        // Tahun lain tidak tersentuh
        assert_eq!(teks(&conn, "SELECT kode FROM sumber_dana WHERE id = 4"), "DAU");

        // Impor ulang tidak menggandakan
        let h = jalankan(&conn, DANA, Opsi::default());
        assert_eq!((h.baru, h.sama), (0, 5));
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM sumber_dana WHERE tahun_anggaran_id = 1"), 6);
    }

    #[test]
    fn pasangan_sumber_dana_bisa_dipilih_atau_dibiarkan() {
        let conn = db();
        conn.execute_batch(
            "INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'DAU', 'DAU'), (2, 1, 'Pajak Daerah', 'Pajak Daerah');",
        ).unwrap();
        let pasangan = HashMap::from([(1, Some("2.2.01.08".to_string())), (2, None)]);
        jalankan(&conn, DANA, Opsi { pasangan, ..Default::default() });
        assert_eq!(teks(&conn, "SELECT kode || ' ' || nama FROM sumber_dana WHERE id = 1"), "2.2.01.08 Dana Alokasi Umum (DAU)");
        assert_eq!(teks(&conn, "SELECT kode FROM sumber_dana WHERE id = 2"), "Pajak Daerah");
    }

    #[test]
    fn satuan_mengganti_daftar_saran() {
        let conn = db();
        assert_eq!(daftar_satuan(&conn).unwrap().len(), 391);
        let h = jalankan(&conn, &[&["Daftar Satuan"], &["Kabupaten Contoh"], &["No", "Nama Satuan"], &["1", "%"], &["2", "Satuan Baru"]], Opsi::default());
        assert_eq!((h.baru, h.sama, h.hilang.len(), h.tahun), (1, 1, 390, None));
        assert_eq!(daftar_satuan(&conn).unwrap(), ["%", "Satuan Baru"]);
    }

    #[test]
    fn berkas_lain_atau_rusak_ditolak() {
        assert!(baca_lembar(&lembar(&[&["No", "Kode", "Uraian", "Satuan", "Harga Satuan"]])).unwrap_err().contains("Database SHS"));
        let rusak: &[&[&str]] = &[&["No", "Kode", "Level", "Nama Akun"], &["1", "5.1", "Kelompok", "Belanja"], &["2", "Total", "", ""]];
        assert!(baca_lembar(&lembar(rusak)).unwrap_err().contains("Baris 3"));
    }

    #[test]
    fn periksa_tidak_mengubah_dan_berkas_rusak_tidak_menahan_yang_lain() {
        let conn = db();
        let folder = std::env::temp_dir().join(format!("referensi-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (baik, rusak) = (folder.join("satuan.xlsx"), folder.join("catatan.xlsx"));
        let mut buku = rust_xlsxwriter::Workbook::new();
        let lembar = buku.add_worksheet();
        for (i, (a, b)) in [("No", "Nama Satuan"), ("1", "Satuan Baru")].iter().enumerate() {
            lembar.write(i as u32, 0, *a).unwrap();
            lembar.write(i as u32, 1, *b).unwrap();
        }
        buku.save(&baik).unwrap();
        std::fs::write(&rusak, "bukan excel").unwrap();
        let opsi = [&rusak, &baik].map(|p| Opsi { path: p.to_string_lossy().into_owned(), ..Default::default() });

        let h = periksa(&conn, 1, &opsi).unwrap();
        assert!(h[0].galat.is_some());
        assert_eq!((h[1].nama.as_str(), h[1].baru), ("satuan.xlsx", 1));
        assert_eq!(daftar_satuan(&conn).unwrap().len(), 391);
        impor(&conn, 1, &opsi).unwrap();
        assert_eq!(daftar_satuan(&conn).unwrap(), ["Satuan Baru"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
