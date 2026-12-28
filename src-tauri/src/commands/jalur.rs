//! Nama program dan kegiatan di atas tiap sub kegiatan. Letaknya terbaca dari kode sub
//! kegiatan, jadi halaman dan ekspor yang hanya memegang kode bisa memakainya juga.

use std::collections::HashMap;

use rusqlite::Connection;
use serde::Serialize;

use super::nama_tahun;
use super::nomenklatur::kunci_kode;

/// Kuncinya kode tanpa nol di depan (`kunci_kode`)
#[derive(Debug, Default, Serialize)]
pub struct NamaJalur {
    pub program: HashMap<String, String>,
    pub kegiatan: HashMap<String, String>,
}

#[derive(Debug, PartialEq)]
pub struct Kepala {
    pub kode: String,
    pub nama: String,
    pub program: bool,
}

pub fn baca(conn: &Connection, tahun: i64) -> Result<NamaJalur, String> {
    // Yang aktif dibaca belakangan supaya menang bila kodenya kembar
    let peta = |tabel: &str| {
        conn.prepare(&format!("SELECT m.kode, {} FROM {tabel} m ORDER BY m.aktif, m.id", nama_tahun::uraian(tabel, "m", "?1")))
            .and_then(|mut s| {
                s.query_map([tahun], |r| Ok((kunci_kode(&r.get::<_, String>(0)?), r.get(1)?)))?.collect()
            })
            .map_err(|e| e.to_string())
    };
    Ok(NamaJalur { program: peta("master_program")?, kegiatan: peta("master_kegiatan")? })
}

/// Kode program dan kegiatan dari kode sub kegiatan. Selain kode sub kegiatan utuh hasilnya None.
fn pecah(kode: &str) -> Option<[String; 2]> {
    let b: Vec<&str> = kode.trim().split('.').collect();
    (b.len() == 6).then(|| [b[..3].join("."), b[..5].join(".")])
}

impl NamaJalur {
    /// Baris program dan kegiatan yang perlu ditulis sebelum sub kegiatan `kode`, bila berbeda dari `sebelum`
    pub fn kepala(&self, kode: &str, sebelum: Option<&str>) -> Vec<Kepala> {
        let Some(ini) = pecah(kode) else { return Vec::new() };
        let lama = sebelum.and_then(pecah);
        ini.into_iter()
            .enumerate()
            .filter(|(i, k)| lama.as_ref().is_none_or(|l| kunci_kode(&l[*i]) != kunci_kode(k)))
            .map(|(i, kode)| {
                let peta = if i == 0 { &self.program } else { &self.kegiatan };
                Kepala { nama: peta.get(&kunci_kode(&kode)).cloned().unwrap_or_default(), kode, program: i == 0 }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kepala_hanya_ditulis_saat_berganti() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.99.01', 'Penunjang');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '2.99.01.2.01', 'Perencanaan'), (1, '2.99.01.2.02', 'Keuangan');",
        )
        .unwrap();
        let n = baca(&conn, nama_tahun::SEMUA).unwrap();
        let nama = |kode, sebelum| n.kepala(kode, sebelum).into_iter().map(|k| (k.nama, k.program)).collect::<Vec<_>>();
        assert_eq!(nama("2.99.01.2.01.0001", None), [("Penunjang".into(), true), ("Perencanaan".into(), false)]);
        assert_eq!(nama("2.99.01.2.01.0002", Some("2.99.01.2.01.0001")), []);
        // Nol di depan boleh ditulis berbeda
        assert_eq!(nama("2.99.1.2.2.1", Some("2.99.01.2.01.0002")), [("Keuangan".into(), false)]);
        assert_eq!(nama("", None), []);
    }
}
