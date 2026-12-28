//! Rencana anggaran kas tiap bulan disandingkan dengan realisasi menurut LPJ SIPD.
//!
//! Rencananya dari `anggaran_kas`, realisasinya dari `realisasi`. Tidak ada yang disimpan di sini.

use std::collections::{BTreeMap, HashMap};

use rusqlite::Connection;
use serde::Serialize;

use super::anggaran_kas::{self, Bulanan};
use super::nomenklatur::kunci_kode;

type Hasil<T> = Result<T, String>;

fn e(x: impl ToString) -> String {
    x.to_string()
}

#[derive(Debug, Serialize)]
pub struct Baris {
    pub kode: String,
    pub uraian: String,
    pub rencana: Bulanan,
    /// Realisasi bulan itu saja; None bila tidak bisa diketahui dari laporan yang ada
    pub realisasi: [Option<f64>; 12],
    /// Realisasi sejak Januari sampai bulan itu; None bila tidak bisa diketahui
    pub sampai: [Option<f64>; 12],
}

#[derive(Debug, Serialize)]
pub struct Sub {
    pub kode: String,
    pub uraian: String,
    pub rekening: Vec<Baris>,
}

#[derive(Debug, Serialize)]
pub struct Banding {
    /// Bulan yang laporannya sudah diunggah
    pub laporan: Vec<usize>,
    pub sub: Vec<Sub>,
}

/// Nominal dan jumlah sampai bulan sebelumnya, menurut laporan tiap bulan
type Laporan = HashMap<usize, (f64, f64)>;

/// Tiap laporan juga menyebut jumlah sampai bulan sebelumnya, jadi satu laporan yang belum
/// diunggah masih bisa diketahui dari laporan sesudahnya.
fn susun_realisasi(ada: &[usize], isi: &Laporan) -> ([Option<f64>; 12], [Option<f64>; 12]) {
    // Indeks 0 adalah awal tahun
    let mut sampai = [None; 13];
    sampai[0] = Some(0.0);
    let mut terakhir = 0.0;
    for &b in ada {
        // Rekening yang tidak ada di laporan bulan ini tidak berubah sejak laporan sebelumnya
        let (nominal, lalu) = isi.get(&b).copied().unwrap_or((0.0, terakhir));
        sampai[b - 1].get_or_insert(lalu);
        terakhir = lalu + nominal;
        sampai[b] = Some(terakhir);
    }
    let bulan = std::array::from_fn(|i| {
        if ada.contains(&(i + 1)) {
            return Some(isi.get(&(i + 1)).map_or(0.0, |(nominal, _)| *nominal));
        }
        Some(sampai[i + 1]? - sampai[i]?)
    });
    (bulan, std::array::from_fn(|i| sampai[i + 1]))
}

pub fn banding(conn: &Connection, anggaran_id: i64) -> Hasil<Banding> {
    #[derive(Default)]
    struct Kerja {
        sub: String,
        uraian_sub: String,
        kode: String,
        uraian: String,
        rencana: Bulanan,
        laporan: Laporan,
    }
    let mut semua = BTreeMap::<(String, String), Kerja>::new();

    let mut stmt = conn
        .prepare(
            "SELECT kode_sub_kegiatan, uraian_sub_kegiatan, kode_rekening, uraian_rekening, bulan, nominal, sd_lalu
             FROM realisasi_rekening WHERE anggaran_id = ?1 ORDER BY bulan",
        )
        .map_err(e)?;
    let mut rows = stmt.query([anggaran_id]).map_err(e)?;
    let mut ada = Vec::<usize>::new();
    while let Some(r) = rows.next().map_err(e)? {
        let (sub, kode): (String, String) = (r.get(0).map_err(e)?, r.get(2).map_err(e)?);
        let bulan = r.get::<_, i64>(4).map_err(e)? as usize;
        if ada.last() != Some(&bulan) {
            ada.push(bulan);
        }
        let k = semua.entry((kunci_kode(&sub), kunci_kode(&kode))).or_default();
        (k.sub, k.kode) = (sub, kode);
        (k.uraian_sub, k.uraian) = (r.get(1).map_err(e)?, r.get(3).map_err(e)?);
        k.laporan.insert(bulan, (r.get(5).map_err(e)?, r.get(6).map_err(e)?));
    }

    for s in anggaran_kas::baca(conn, anggaran_id)?.sub {
        for b in s.rekening {
            let k = semua.entry((kunci_kode(&s.kode), kunci_kode(&b.kode))).or_default();
            // Penulisan di Aerarium yang ditampilkan, supaya cocok dengan halaman lain
            (k.sub, k.uraian_sub, k.kode, k.uraian) = (s.kode.clone(), s.uraian.clone(), b.kode, b.uraian);
            k.rencana.iter_mut().zip(b.bulan).for_each(|(x, n)| *x += n);
        }
    }

    let mut sub = Vec::<(String, Sub)>::new();
    for ((kunci, _), k) in semua {
        let (realisasi, sampai) = susun_realisasi(&ada, &k.laporan);
        let kosong = k.rencana.iter().all(|n| *n == 0.0) && realisasi.iter().chain(&sampai).flatten().all(|n| *n == 0.0);
        if kosong {
            continue;
        }
        if sub.last().map(|(s, _)| s) != Some(&kunci) {
            sub.push((kunci, Sub { kode: k.sub, uraian: k.uraian_sub, rekening: Vec::new() }));
        }
        if let Some((_, s)) = sub.last_mut() {
            s.rekening.push(Baris { kode: k.kode, uraian: k.uraian, rencana: k.rencana, realisasi, sampai });
        }
    }
    Ok(Banding { laporan: ada, sub: sub.into_iter().map(|(_, s)| s).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATK: &str = "5.1.02.01.001.00024";
    const LISTRIK: &str = "5.1.02.02.001.00061";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2030, 1);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO anggaran_kas (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal) VALUES
                (1, '2.13.01.2.01.01', '{ATK}', 1, 100), (1, '2.13.01.2.01.01', '{ATK}', 3, 300);"
        ))
        .unwrap();
        conn
    }

    fn lpj(conn: &Connection, kode: &str, bulan: i64, sd_lalu: f64, nominal: f64) {
        conn.execute(
            "INSERT INTO realisasi_rekening
                (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal, sd_lalu, pagu, uraian_sub_kegiatan, uraian_rekening)
             VALUES (1, '2.13.01.2.01.0001', ?1, ?2, ?3, ?4, 0, 'S', 'R')",
            rusqlite::params![kode, bulan, nominal, sd_lalu],
        )
        .unwrap();
    }

    #[test]
    fn rencana_dan_realisasi_bertemu_walau_penulisan_kodenya_berbeda() {
        let conn = db();
        lpj(&conn, ATK, 1, 0.0, 80.0);
        lpj(&conn, LISTRIK, 1, 0.0, 50.0);
        let h = banding(&conn, 1).unwrap();
        assert_eq!((h.laporan, h.sub.len(), h.sub[0].rekening.len()), (vec![1], 1, 2));
        let [atk, listrik] = &h.sub[0].rekening[..] else { panic!() };
        assert_eq!((atk.rencana[0], atk.realisasi[0], atk.sampai[0]), (100.0, Some(80.0), Some(80.0)));
        assert_eq!((atk.realisasi[1], atk.sampai[1]), (None, None));
        // Dibelanjakan tanpa rencana tetap terlihat
        assert_eq!((listrik.rencana, listrik.realisasi[0]), ([0.0; 12], Some(50.0)));
    }

    #[test]
    fn bulan_tanpa_laporan_diketahui_dari_laporan_sesudahnya() {
        let isi = Laporan::from([(1, (80.0, 0.0)), (3, (20.0, 110.0)), (6, (-10.0, 200.0))]);
        let (bulan, sampai) = susun_realisasi(&[1, 3, 6], &isi);
        assert_eq!(bulan[..7], [Some(80.0), Some(30.0), Some(20.0), None, None, Some(-10.0), None]);
        assert_eq!(sampai[..7], [Some(80.0), Some(110.0), Some(130.0), None, Some(200.0), Some(190.0), None]);
        // Rekening yang belum muncul di laporan berarti belum dibelanjakan
        assert_eq!(susun_realisasi(&[1], &Laporan::new()).0[0], Some(0.0));
    }

    #[test]
    fn tanpa_rencana_dan_tanpa_laporan_kosong() {
        let conn = db();
        conn.execute("DELETE FROM anggaran_kas", []).unwrap();
        let h = banding(&conn, 1).unwrap();
        assert!(h.laporan.is_empty() && h.sub.is_empty());
    }
}
