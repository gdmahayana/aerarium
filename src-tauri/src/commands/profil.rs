//! Profil OPD: nama, singkatan, daerah, dan bidang urusan dinas yang memakai database ini.
//! Diisi sekali saat aplikasi pertama dibuka, lalu dipakai laporan, usulan SHS, dan impor
//! nomenklatur. Satu database untuk satu OPD.

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::nomenklatur::{pasang_nomenklatur_bawaan, rapikan};
use super::realisasi_fisik::{pengaturan, simpan_pengaturan};

type Hasil<T> = Result<T, String>;

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

const KUNCI: &str = "profil_opd";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profil {
    pub nama: String,
    pub singkatan: String,
    /// Mis. "Kabupaten Contoh"
    pub daerah: String,
    /// Mis. "2.13". Program penunjang, yang di SIPD berkode X.XX, dicatat dengan kode ini.
    pub bidang_urusan: String,
}

#[derive(Debug, Serialize)]
pub struct IsiProfil {
    /// None bila belum pernah diisi
    pub profil: Option<Profil>,
    /// Isian awal dari data yang sudah ada, untuk database yang dipakai sebelum ada profil
    pub saran: Profil,
}

pub fn baca(conn: &Connection) -> Hasil<Option<Profil>> {
    pengaturan(conn, KUNCI)?.map(|p| serde_json::from_str(&p).map_err(e)).transpose()
}

pub fn isi(conn: &Connection) -> Hasil<IsiProfil> {
    let profil = baca(conn)?;
    let saran = if profil.is_none() { saran(conn)? } else { Profil::default() };
    Ok(IsiProfil { profil, saran })
}

fn saran(conn: &Connection) -> Hasil<Profil> {
    // Sebelum ada profil, nama dinas tersimpan bersama penanda tangan laporan dan di tiap usulan SHS
    let dari_laporan = pengaturan(conn, "penanda_laporan")?
        .and_then(|p| serde_json::from_str::<serde_json::Value>(&p).ok())
        .and_then(|p| p["opd"].as_str().map(rapikan))
        .unwrap_or_default();
    let (dari_usulan, singkatan): (String, String) = conn
        .query_row("SELECT opd, singkatan FROM usulan_shs ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(e)?
        .unwrap_or_default();
    let nama = if dari_laporan.is_empty() { rapikan(&dari_usulan) } else { dari_laporan };
    let (nama, daerah) = pisah_daerah(&nama);
    Ok(Profil { nama, singkatan: rapikan(&singkatan), daerah, bidang_urusan: bidang_dipakai(conn)?.unwrap_or_default() })
}

/// "Dinas Contoh Kabupaten Contoh" menjadi nama dinas dan daerahnya.
fn pisah_daerah(nama: &str) -> (String, String) {
    [" Kabupaten ", " Kota ", " Provinsi "]
        .iter()
        .find_map(|k| nama.rfind(k))
        .map_or((nama.to_string(), String::new()), |i| (nama[..i].to_string(), nama[i + 1..].to_string()))
}

/// Bidang urusan sub kegiatan yang sudah dianggarkan, bila hanya satu. Master Data tidak bisa
/// menjadi dasar karena dulu selalu berisi urusan 2.13, dinas apa pun yang memakainya.
fn bidang_dipakai(conn: &Connection) -> Hasil<Option<String>> {
    let kode: Vec<String> = conn
        .prepare(
            "SELECT DISTINCT m.kode FROM anggaran_sub_kegiatan s JOIN master_sub_kegiatan m ON m.id = s.master_sub_kegiatan_id",
        )
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .map_err(e)?;
    let mut bidang: Vec<String> =
        kode.iter().filter_map(|k| bidang_sah(&k.split('.').take(2).collect::<Vec<_>>().join("."))).collect();
    bidang.sort();
    bidang.dedup();
    Ok(if bidang.len() == 1 { bidang.pop() } else { None })
}

/// "2.13", atau "1.2" yang dibaca 1.02. None bila bukan kode bidang urusan.
fn bidang_sah(kode: &str) -> Option<String> {
    let (urusan, bidang) = kode.trim().split_once('.')?;
    let angka = |s: &str, maks: usize| !s.is_empty() && s.len() <= maks && s.bytes().all(|b| b.is_ascii_digit());
    (angka(urusan, 1) && angka(bidang, 2)).then(|| format!("{urusan}.{bidang:0>2}"))
}

/// Simpan profil. Nomenklatur bidang urusannya ikut dipasang bila tersedia di aplikasi dan
/// belum ada di Master Data. Anggaran dan Master Data yang sudah ada tidak diubah.
pub fn simpan(conn: &mut Connection, p: &Profil) -> Hasil<Profil> {
    let p = Profil {
        nama: rapikan(&p.nama),
        singkatan: rapikan(&p.singkatan),
        daerah: rapikan(&p.daerah),
        bidang_urusan: bidang_sah(&p.bidang_urusan).ok_or("Bidang urusan ditulis seperti 2.13 atau 1.02")?,
    };
    if p.nama.is_empty() {
        return Err("Nama OPD belum diisi".into());
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(e)?;
    simpan_pengaturan(&tx, KUNCI, &serde_json::to_string(&p).map_err(e)?)?;
    pasang_nomenklatur_bawaan(&tx, &p.bidang_urusan)?;
    tx.commit().map_err(e)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::nomenklatur::pasang_katalog_bawaan;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        pasang_katalog_bawaan(&mut conn).unwrap();
        conn
    }

    fn profil(bidang: &str) -> Profil {
        Profil { nama: " Dinas  Contoh ".into(), singkatan: "DC".into(), daerah: "Kabupaten Contoh".into(), bidang_urusan: bidang.into() }
    }

    fn hitung(conn: &Connection, tabel: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {tabel}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn database_baru_tidak_berisi_nomenklatur_sampai_profil_diisi() {
        let mut conn = db();
        assert_eq!(hitung(&conn, "master_program"), 0);
        assert!(hitung(&conn, "rekening") > 0);
        let awal = isi(&conn).unwrap();
        assert_eq!((awal.profil, awal.saran), (None, Profil::default()));

        let p = simpan(&mut conn, &profil("1.2")).unwrap();
        assert_eq!((p.nama.as_str(), p.bidang_urusan.as_str()), ("Dinas Contoh", "1.02"));
        assert_eq!(baca(&conn).unwrap(), Some(p));
        assert_eq!(hitung(&conn, "master_program"), 0);

        simpan(&mut conn, &profil("2.13")).unwrap();
        assert_eq!(hitung(&conn, "master_sub_kegiatan"), 115);
        // Yang sengaja dihapus tidak kembali saat profil disimpan lagi
        conn.execute("DELETE FROM master_sub_kegiatan WHERE kode = '2.13.05.2.01.0009'", []).unwrap();
        simpan(&mut conn, &profil("2.13")).unwrap();
        assert_eq!(hitung(&conn, "master_sub_kegiatan"), 114);
    }

    #[test]
    fn isian_yang_salah_tidak_tersimpan() {
        let mut conn = db();
        for bidang in ["", "2", "2.", "2.133", "X.XX", "2.13.01"] {
            assert!(simpan(&mut conn, &profil(bidang)).is_err(), "{bidang}");
        }
        assert!(simpan(&mut conn, &Profil { nama: " ".into(), ..profil("2.13") }).is_err());
        assert_eq!((baca(&conn).unwrap(), hitung(&conn, "master_program")), (None, 0));
    }

    #[test]
    fn database_lama_mendapat_saran_dan_isinya_tetap() {
        let mut conn = db();
        conn.execute_batch(
            r#"INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.13.01', 'Penunjang'), (2, '1.02.02', 'Program saya');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '2.13.01.2.01', 'K'), (2, 2, '1.02.02.2.01', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
                (1, 1, '2.13.01.2.01.0001', 'Bawaan'), (2, 2, '1.02.02.2.01.0001', 'Dipakai');
            INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 2, 500);
            INSERT INTO usulan_shs (tahun_anggaran_id, opd, singkatan) VALUES (1, 'Dinas Lain', 'DC');
            INSERT INTO pengaturan (kunci, nilai) VALUES ('penanda_laporan', '{"opd":"Dinas Contoh Kabupaten Contoh","jabatan":"J","nama":"N"}');"#,
        )
        .unwrap();
        let saran = isi(&conn).unwrap().saran;
        assert_eq!(saran, Profil { nama: "Dinas Contoh".into(), ..profil("1.02") });

        simpan(&mut conn, &saran).unwrap();
        assert_eq!((hitung(&conn, "master_sub_kegiatan"), hitung(&conn, "anggaran_sub_kegiatan")), (2, 1));

        // Dua bidang urusan di anggaran: tidak ditebak
        conn.execute_batch("INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 5)").unwrap();
        assert_eq!(bidang_dipakai(&conn).unwrap(), None);
    }
}
