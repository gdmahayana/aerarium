//! Kode rekening bertingkat: `5.1.02.01.001.00024` dibaca sebagai akun, kelompok,
//! jenis, objek, rincian objek, dan sub rincian objek, masing-masing dengan namanya.
//!
//! Katalog bawaan (`data/rekening.csv`) diambil dari RKA cetakan SIPD-RI tahun 2027,
//! ditambah nama akun, kelompok, dan jenis yang umum. Isinya belum semua rekening
//! yang ada di Kepmendagri; rekening tanpa nama tetap tampil dengan induknya.

use std::collections::HashMap;
use std::sync::OnceLock;

use rusqlite::{params, types::Value, Connection, OptionalExtension};
use serde::Serialize;

use super::nama_tahun;
use super::nomenklatur::kunci_kode;

const KATALOG: &str = include_str!("../data/rekening.csv");

const TINGKAT: [&str; 6] =
    ["akun", "kelompok", "jenis", "objek", "rincian objek", "sub rincian objek"];

/// Satu tingkat dari kode rekening.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Jenjang {
    pub kode: String,
    pub tingkat: &'static str,
    /// None bila namanya belum diketahui
    pub uraian: Option<String>,
}

fn katalog() -> &'static HashMap<String, (&'static str, &'static str)> {
    static ISI: OnceLock<HashMap<String, (&'static str, &'static str)>> = OnceLock::new();
    ISI.get_or_init(|| {
        KATALOG
            .lines()
            .skip(1)
            .filter_map(|b| b.split_once(','))
            .map(|(kode, uraian)| (kunci_kode(kode), (kode, uraian.trim_matches('"'))))
            .collect()
    })
}

/// Nama dari katalog bawaan.
pub fn nama_bawaan(kode: &str) -> Option<&'static str> {
    katalog().get(&kunci_kode(kode)).map(|(_, uraian)| *uraian)
}

/// Uraian yang hanya mengulang kodenya. Impor SHS versi lama mengisi rekening seperti
/// ini karena file SHS tidak memuat nama rekening.
pub fn belum_bernama(kode: &str, uraian: &str) -> bool {
    let uraian = uraian.trim();
    let sisa = ["Kelompok ", "Jenis ", "Objek ", "Rincian Objek "]
        .iter()
        .find_map(|awalan| uraian.strip_prefix(awalan))
        .unwrap_or(uraian);
    // Versi lama juga menamai semua akun "Belanja", termasuk yang bukan 5
    uraian.is_empty() || sisa == kode.trim() || (!kode.contains('.') && uraian == "Belanja")
}

/// Kode dalam bagan akun: angka bertingkat yang akunnya satu angka, 1 sampai 9.
/// Harga seperti `45000` bukan kode.
pub fn kode_sah(kode: &str) -> bool {
    let mut bagian = kode.trim().split('.');
    bagian.next().is_some_and(|a| a.len() == 1 && matches!(a.as_bytes()[0], b'1'..=b'9'))
        && bagian.all(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()))
}

/// Impor SHS yang kolomnya bergeser mencatat harga dan judul kolom sebagai rekening.
/// Yang dipakai rincian atau sudah diberi nama tidak dihapus.
pub fn bersihkan_bukan_kode(conn: &Connection) -> rusqlite::Result<()> {
    let calon: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, kode, uraian FROM rekening WHERE id NOT IN (SELECT rekening_id FROM rincian_rekening)")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, ..) in calon.iter().filter(|(_, kode, uraian)| !kode_sah(kode) && belum_bernama(kode, uraian)) {
        conn.execute("DELETE FROM rekening WHERE id = ?1", [id])?;
    }
    Ok(())
}

/// Untuk ditampilkan di sebelah kodenya, supaya kode tidak muncul dua kali.
pub fn uraian_tampil(kode: &str, uraian: String) -> String {
    if belum_bernama(kode, &uraian) {
        return nama_bawaan(kode).unwrap_or("(nama belum ada)").to_string();
    }
    uraian
}

/// Nama rekening dari master data, dilengkapi katalog bawaan.
pub struct Kamus(HashMap<String, String>);

impl Kamus {
    pub fn muat(conn: &Connection, tahun: i64) -> rusqlite::Result<Self> {
        let mut nama: HashMap<String, String> =
            katalog().iter().map(|(k, (_, u))| (k.clone(), u.to_string())).collect();
        let mut stmt = conn.prepare(&format!("SELECT r.kode, {} FROM rekening r", nama_tahun::uraian("rekening", "r", "?1")))?;
        let baris = stmt.query_map([tahun], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for b in baris {
            let (kode, uraian) = b?;
            if !belum_bernama(&kode, &uraian) {
                nama.insert(kunci_kode(&kode), uraian);
            }
        }
        Ok(Kamus(nama))
    }

    /// Seperti `muat`, ditambah nama kode barang: yang tersimpan lebih dulu, lalu daftar kodefikasi.
    pub fn muat_semua(conn: &Connection, tahun: i64) -> rusqlite::Result<Self> {
        let mut kamus = Self::muat(conn, tahun)?;
        let mut stmt = conn.prepare("SELECT kode, uraian FROM kode_barang")?;
        for b in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (kode, uraian) = b?;
            if !belum_bernama(&kode, &uraian) {
                kamus.0.entry(kunci_kode(&kode)).or_insert(uraian);
            }
        }
        for (kunci, uraian) in super::usulan_shs::nama_kode_barang() {
            kamus.0.entry(kunci).or_insert(uraian);
        }
        Ok(kamus)
    }

    /// Peta kode (tanpa nol di depan) ke nama
    pub fn semua(self) -> HashMap<String, String> {
        self.0
    }

    pub fn nama(&self, kode: &str) -> Option<&str> {
        self.0.get(&kunci_kode(kode)).map(String::as_str)
    }

    /// Semua tingkat dari akun sampai kode itu sendiri.
    pub fn jenjang(&self, kode: &str) -> Vec<Jenjang> {
        let bagian: Vec<&str> = kode.trim().split('.').collect();
        (1..=bagian.len())
            .map(|n| {
                let kode = bagian[..n].join(".");
                Jenjang {
                    tingkat: TINGKAT.get(n - 1).copied().unwrap_or("rincian"),
                    uraian: self.nama(&kode).map(String::from),
                    kode,
                }
            })
            .collect()
    }
}

/// Simpan rekening. Yang sudah ada hanya diganti namanya bila tadinya belum bernama.
/// Mengembalikan (id, baru, dinamai).
pub fn simpan(conn: &Connection, kode: &str, uraian: &str) -> rusqlite::Result<(i64, bool, bool)> {
    let kode = kode.trim();
    let uraian = match belum_bernama(kode, uraian) {
        true => nama_bawaan(kode).unwrap_or(uraian.trim()),
        false => uraian.trim(),
    };
    let ada: Option<(i64, String)> = conn
        .query_row("SELECT id, uraian FROM rekening WHERE kode = ?1", [kode], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if let Some((id, lama)) = ada {
        let dinamai = belum_bernama(kode, &lama) && !belum_bernama(kode, uraian);
        if dinamai {
            conn.execute("UPDATE rekening SET uraian = ?1 WHERE id = ?2", params![uraian, id])?;
        }
        return Ok((id, false, dinamai));
    }
    // Uraian tidak boleh kosong di tampilan mana pun
    let uraian = if uraian.is_empty() { kode } else { uraian };
    conn.execute(
        "INSERT INTO rekening (kode, uraian, level) VALUES (?1, ?2, ?3)",
        params![kode, uraian, kode.split('.').count() as i64],
    )?;
    Ok((conn.last_insert_rowid(), true, false))
}

/// Rekening belanja untuk rincian, memuat semua kata yang dicari. Yang sudah dipakai lebih dulu,
/// lalu sub rincian objek, karena hanya tingkat itu yang bisa dipilih di SIPD.
pub fn cari_belanja(conn: &Connection, tahun: i64, kata: &str) -> rusqlite::Result<Vec<(i64, String, String)>> {
    let pola: Vec<String> = kata.split_whitespace().map(|k| format!("%{k}%")).collect();
    let nilai = std::iter::once(Value::from(tahun)).chain(pola.iter().cloned().map(Value::from));
    let syarat: String = (2..pola.len() + 2).map(|n| format!(" AND (kode LIKE ?{n} OR uraian LIKE ?{n})")).collect();
    conn.prepare(&format!(
        "SELECT id, kode, uraian FROM (SELECT r.id, r.kode, r.level, {} AS uraian FROM rekening r) WHERE kode LIKE '5%'{syarat}
         ORDER BY id IN (SELECT rekening_id FROM rincian_rekening) DESC, level = 6 DESC, kode LIMIT 20",
        nama_tahun::uraian("rekening", "r", "?1")
    ))?
    .query_map(rusqlite::params_from_iter(nilai), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
    .collect()
}

/// Isi Master Data dengan katalog bawaan dan beri nama rekening lama yang belum
/// bernama. Nama yang pernah disunting tidak diubah.
pub fn pasang_katalog(conn: &Connection) -> rusqlite::Result<()> {
    let lama: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, kode, uraian FROM rekening")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut terpakai = std::collections::HashSet::new();
    for (id, kode, uraian) in &lama {
        terpakai.insert(kunci_kode(kode));
        if let (true, Some(nama)) = (belum_bernama(kode, uraian), nama_bawaan(kode)) {
            conn.execute("UPDATE rekening SET uraian = ?1 WHERE id = ?2", params![nama, id])?;
        }
    }
    for (kunci, (kode, uraian)) in katalog() {
        if !terpakai.contains(kunci) {
            simpan(conn, kode, uraian)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn
    }

    fn uraian(conn: &Connection, kode: &str) -> String {
        conn.query_row("SELECT uraian FROM rekening WHERE kode = ?1", [kode], |r| r.get(0)).unwrap()
    }

    #[test]
    fn katalog_punya_semua_induk() {
        for (kode, uraian) in katalog().values() {
            assert!(!belum_bernama(kode, uraian), "{kode}");
            let mut sisa = *kode;
            while let Some((induk, _)) = sisa.rsplit_once('.') {
                assert!(nama_bawaan(induk).is_some(), "{induk} tidak ada di katalog");
                sisa = induk;
            }
        }
    }

    #[test]
    fn kode_dibaca_bertingkat() {
        let j = Kamus::muat(&db(), nama_tahun::SEMUA).unwrap().jenjang("5.1.02.01.001.00024");
        let isi: Vec<_> = j.iter().map(|j| (j.tingkat, j.uraian.as_deref().unwrap())).collect();
        assert_eq!(isi, [
            ("akun", "Belanja Daerah"),
            ("kelompok", "Belanja Operasi"),
            ("jenis", "Belanja Barang dan Jasa"),
            ("objek", "Belanja Barang"),
            ("rincian objek", "Belanja Barang Pakai Habis"),
            ("sub rincian objek", "Belanja Alat/Bahan untuk Kegiatan Kantor-Alat Tulis Kantor"),
        ]);
    }

    #[test]
    fn rekening_tak_dikenal_tetap_punya_induk() {
        let j = Kamus::muat(&db(), nama_tahun::SEMUA).unwrap().jenjang("5.1.02.01.001.99999");
        assert_eq!(j[4].uraian.as_deref(), Some("Belanja Barang Pakai Habis"));
        assert_eq!(j[5].uraian, None);
        let k = "5.1.02.01.001.99999";
        assert_eq!(uraian_tampil(k, k.into()), "(nama belum ada)");
        assert_eq!(uraian_tampil(k, "Belanja Uji".into()), "Belanja Uji");
    }

    #[test]
    fn pencarian_hanya_belanja_dan_mendahulukan_sub_rincian() {
        let conn = db();
        pasang_katalog(&conn).unwrap();
        conn.execute("INSERT INTO rekening (kode, uraian, level) VALUES ('4.1.04.15.059.00004', 'Pengembalian Belanja Alat Tulis Kantor', 6)", []).unwrap();
        let h = cari_belanja(&conn, nama_tahun::SEMUA, "tulis kantor alat").unwrap();
        assert_eq!(h[0].1, "5.1.02.01.001.00024");
        assert!(h.iter().all(|r| r.1.starts_with('5')));
        assert_eq!(cari_belanja(&conn, nama_tahun::SEMUA, "5.1.02").unwrap()[0].1.split('.').count(), 6);
    }

    #[test]
    fn rekening_lama_dinamai_tanpa_mengubah_suntingan() {
        let conn = db();
        conn.execute_batch(
            "INSERT INTO rekening (id, kode, uraian, level) VALUES
                (1, '5.1.02.01.001.00024', '5.1.02.01.001.00024', 6),
                (2, '5.1.02.01', 'Objek 5.1.02.01', 4),
                (3, '5.1.02.01.001.00052', 'Makan rapat', 6),
                (4, '4', 'Belanja', 1),
                (5, '5.1.02.01.001.99999', '5.1.02.01.001.99999', 6);",
        ).unwrap();
        pasang_katalog(&conn).unwrap();
        assert_eq!(uraian(&conn, "5.1.02.01.001.00024"), "Belanja Alat/Bahan untuk Kegiatan Kantor-Alat Tulis Kantor");
        assert_eq!(uraian(&conn, "5.1.02.01"), "Belanja Barang");
        assert_eq!(uraian(&conn, "5.1.02.01.001.00052"), "Makan rapat");
        assert_eq!(uraian(&conn, "4"), "Pendapatan Daerah");
        assert_eq!(uraian(&conn, "5.1.02.01.001.99999"), "5.1.02.01.001.99999");
        assert_eq!(uraian(&conn, "5.2.02"), "Belanja Modal Peralatan dan Mesin");
        // id tetap, jadi rincian yang memakainya tidak terputus
        let id: i64 = conn.query_row("SELECT id FROM rekening WHERE kode = '5.1.02.01.001.00024'", [], |r| r.get(0)).unwrap();
        assert_eq!(id, 1);
    }

    #[test]
    fn simpan_memberi_nama_yang_tadinya_kosong() {
        let conn = db();
        let k = "5.1.02.01.001.99999";
        assert_eq!(simpan(&conn, k, k).unwrap(), (1, true, false));
        assert_eq!(simpan(&conn, k, "Belanja Uji").unwrap(), (1, false, true));
        assert_eq!(simpan(&conn, k, "Nama lain").unwrap(), (1, false, false));
        assert_eq!(uraian(&conn, k), "Belanja Uji");
    }
}
