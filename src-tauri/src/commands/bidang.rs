//! Tag bidang di Data Referensi. Satu sub kegiatan dipegang satu bidang, sedangkan satu bidang
//! bisa memegang sub kegiatan dari program mana saja. Berlaku untuk semua tahun anggaran.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};
use serde::Serialize;

use super::nama_tahun::{self, uraian};
use super::nomenklatur::rapikan;

type Hasil<T> = Result<T, String>;

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

#[derive(Debug, Serialize, Clone)]
pub struct Bidang {
    pub id: i64,
    pub nama: String,
    /// Otomatis memegang program penunjang (xx.xx.01) yang belum diberi bidang
    pub penunjang: bool,
}

#[derive(Debug, Serialize)]
pub struct SubBidang {
    pub kode: String,
    pub uraian: String,
    pub program: String,
    pub bidang_id: Option<i64>,
    /// Ada di anggaran tahun yang diminta
    pub dianggarkan: bool,
}

#[derive(Debug, Serialize)]
pub struct DaftarBidang {
    pub bidang: Vec<Bidang>,
    pub sub: Vec<SubBidang>,
}

pub struct Peta {
    pub bidang: Vec<Bidang>,
    /// None berarti sengaja dikosongkan
    diatur: HashMap<String, Option<i64>>,
}

impl Peta {
    pub fn cari(&self, kode_sub: &str) -> Option<&Bidang> {
        match self.diatur.get(kode_sub) {
            Some(id) => self.bidang.iter().find(|b| Some(b.id) == *id),
            None if kode_sub.split('.').nth(2) == Some("01") => self.bidang.iter().find(|b| b.penunjang),
            None => None,
        }
    }
}

pub fn peta(conn: &Connection) -> Hasil<Peta> {
    let bidang = conn
        .prepare("SELECT id, nama, penunjang FROM bidang ORDER BY nama COLLATE NOCASE")
        .and_then(|mut s| s.query_map([], |r| Ok(Bidang { id: r.get(0)?, nama: r.get(1)?, penunjang: r.get(2)? }))?.collect())
        .map_err(e)?;
    let diatur = conn
        .prepare("SELECT kode_sub_kegiatan, bidang_id FROM sub_kegiatan_bidang")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(e)?;
    Ok(Peta { bidang, diatur })
}

pub fn daftar(conn: &Connection, tahun_anggaran_id: Option<i64>) -> Hasil<DaftarBidang> {
    let peta = peta(conn)?;
    let tahun = tahun_anggaran_id.map_or(Ok(nama_tahun::SEMUA), |id| nama_tahun::dari_tahun_id(conn, id)).map_err(e)?;
    let dianggarkan: HashSet<i64> = conn
        .prepare("SELECT s.master_sub_kegiatan_id FROM anggaran_sub_kegiatan s JOIN anggaran a ON a.id = s.anggaran_id WHERE a.tahun_anggaran_id = ?1")
        .and_then(|mut s| s.query_map([tahun_anggaran_id], |r| r.get(0))?.collect())
        .map_err(e)?;
    let sub: Vec<(i64, String, String, String, bool)> = conn
        .prepare(
            &format!("SELECT s.id, s.kode, {}, {}, s.aktif FROM master_sub_kegiatan s
             JOIN master_kegiatan k ON k.id = s.master_kegiatan_id JOIN master_program p ON p.id = k.master_program_id
             ORDER BY s.kode", uraian("master_sub_kegiatan", "s", "?1"), uraian("master_program", "p", "?1")),
        )
        .and_then(|mut s| s.query_map([tahun], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect())
        .map_err(e)?;
    let sub = sub
        .into_iter()
        .filter(|(id, .., aktif)| *aktif || dianggarkan.contains(id))
        .map(|(id, kode, uraian, program, _)| SubBidang {
            bidang_id: peta.cari(&kode).map(|b| b.id), dianggarkan: dianggarkan.contains(&id), kode, uraian, program,
        })
        .collect();
    Ok(DaftarBidang { bidang: peta.bidang, sub })
}

/// Tag baru bila `id` kosong, selain itu ganti namanya.
pub fn simpan(conn: &Connection, id: Option<i64>, nama: &str) -> Hasil<i64> {
    let nama = rapikan(nama);
    if nama.is_empty() {
        return Err("Nama bidang belum diisi".into());
    }
    let kembar: bool = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM bidang WHERE nama = ?1 AND id IS NOT ?2)", params![nama, id], |r| r.get(0))
        .map_err(e)?;
    if kembar {
        return Err(format!("Bidang \"{nama}\" sudah ada"));
    }
    match id {
        Some(id) => conn.execute("UPDATE bidang SET nama = ?2 WHERE id = ?1", params![id, nama]).map(|_| id),
        None => conn.execute("INSERT INTO bidang (nama) VALUES (?1)", [&nama]).map(|_| conn.last_insert_rowid()),
    }
    .map_err(e)
}

/// Sub kegiatannya menjadi tanpa bidang; realisasi yang sudah masuk tidak berubah.
pub fn hapus(conn: &Connection, id: i64) -> Hasil<()> {
    conn.execute("DELETE FROM bidang WHERE id = ?1", [id]).map(|_| ()).map_err(e)
}

pub fn pasang(conn: &Connection, kode_sub: &[String], bidang_id: Option<i64>) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    for kode in kode_sub {
        tx.execute("INSERT OR REPLACE INTO sub_kegiatan_bidang (kode_sub_kegiatan, bidang_id) VALUES (?1, ?2)", params![kode, bidang_id])
            .map_err(e)?;
    }
    tx.commit().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PENUNJANG: &str = "2.13.01.2.01.0001";
    const LAIN: &str = "2.13.02.2.01.0001";

    #[test]
    fn satu_bidang_memegang_sub_kegiatan_lintas_program() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        let nama = |kode: &str| peta(&conn).unwrap().cari(kode).map(|b| b.nama.clone());
        // Program penunjang bawaannya sekretariat; yang lain menunggu diatur
        assert_eq!((nama(PENUNJANG).as_deref(), nama(LAIN)), (Some("Sekretariat"), None));

        let id = simpan(&conn, None, " Bidang  Pemdes ").unwrap();
        assert!(simpan(&conn, None, "bidang pemdes").unwrap_err().contains("sudah ada"));
        pasang(&conn, &[PENUNJANG.into(), LAIN.into()], Some(id)).unwrap();
        simpan(&conn, Some(id), "Pemerintahan Desa").unwrap();
        assert_eq!((nama(PENUNJANG).as_deref(), nama(LAIN).as_deref()), (Some("Pemerintahan Desa"), Some("Pemerintahan Desa")));

        // Tag yang dihapus tidak diam-diam pindah ke sekretariat
        hapus(&conn, id).unwrap();
        assert_eq!((nama(PENUNJANG), nama(LAIN)), (None, None));
    }

    #[test]
    fn penugasan_lama_ikut_pindah() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!("
            DROP TABLE sub_kegiatan_bidang; DROP TABLE bidang; DROP TABLE cara_fisik; DROP TABLE realisasi_volume;
            DELETE FROM migrasi WHERE versi >= 32;
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            CREATE TABLE realisasi_volume (
                anggaran_id INTEGER NOT NULL, item_id INTEGER NOT NULL, bulan INTEGER NOT NULL, kode_sub_kegiatan TEXT NOT NULL,
                kode_rekening TEXT NOT NULL, uraian TEXT NOT NULL, satuan TEXT NOT NULL, volume REAL NOT NULL, nilai REAL,
                harga REAL NOT NULL, created_at TEXT DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY (anggaran_id, item_id, bulan));
            INSERT INTO realisasi_volume VALUES (1, 7, 1, '{LAIN}', 'r', 'Kertas', 'Rim', 4, NULL, 100, '2030-02-01');
            CREATE TABLE bidang_sub_kegiatan (anggaran_id INTEGER NOT NULL, kode_sub_kegiatan TEXT NOT NULL, bidang TEXT NOT NULL,
                PRIMARY KEY (anggaran_id, kode_sub_kegiatan));
            INSERT INTO bidang_sub_kegiatan VALUES (1, '{LAIN}', 'Pemdes'), (1, '{PENUNJANG}', 'sekretariat');
        ")).unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        let p = peta(&conn).unwrap();
        assert_eq!(p.bidang.iter().map(|b| b.nama.as_str()).collect::<Vec<_>>(), ["Pemdes", "Sekretariat"]);
        assert_eq!((p.cari(LAIN).unwrap().nama.as_str(), p.cari(PENUNJANG).unwrap().nama.as_str()), ("Pemdes", "Sekretariat"));
        let (volume, bukti): (f64, String) = conn
            .query_row("SELECT volume, bukti FROM realisasi_volume", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((volume, bukti.as_str()), (4.0, ""));
    }
}
