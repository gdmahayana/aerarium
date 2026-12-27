//! Rujukan kode bersama: rekening, kode barang, dan SHS dalam satu pohon kode.
//!
//! Ketiganya memakai bagan akun yang sama (1 aset, 5 belanja, 8 beban, dan seterusnya).
//! Hubungan kode barang dengan rekening tidak ditebak dari angkanya, tetapi dibaca
//! dari SHS, yang memuat kelompok barang dan rekening untuk setiap item.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rusqlite::{params, Connection};
use serde::Serialize;

use super::nama_tahun;
use super::rekening::{kode_sah, Jenjang, Kamus};

type Hasil<T> = rusqlite::Result<T>;
/// Kode sebagai angka per tingkat, jadi `5.1.2` sama dengan `5.1.02` dan urutannya benar.
type Kunci = Vec<u64>;

/// Kelompok barang terdiri dari 6 tingkat; tingkat ketujuh adalah nomor item SHS.
const TINGKAT_KELOMPOK: usize = 6;
const BATAS_SHS: usize = 100;

fn kunci(kode: &str) -> Option<Kunci> {
    kode.trim().split('.').map(|b| b.trim().parse().ok()).collect()
}

/// Akun 4, 5, dan 6 dipakai untuk anggaran; sisanya untuk barang, neraca, dan beban.
fn jenis(k: &Kunci) -> &'static str {
    if matches!(k[0], 4..=6) { "rekening" } else { "barang" }
}

#[derive(Debug, Serialize)]
pub struct Simpul {
    pub kode: String,
    pub level: usize,
    pub nama: Option<String>,
    pub jenis: &'static str,
    /// Item SHS tahun ini di kode ini dan di bawahnya
    pub jumlah_shs: i64,
    /// Nilai rincian belanja tahun ini di kode ini dan di bawahnya
    pub nilai: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct ShsRingkas {
    pub id: i64,
    pub jenis: String,
    pub sumber: String,
    pub kode: String,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub satuan: String,
    pub harga: f64,
    pub kelompok: Option<String>,
    pub rekening: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Terkait {
    pub kode: String,
    pub nama: Option<String>,
    pub jumlah_shs: i64,
}

#[derive(Debug, Serialize)]
pub struct Pemakai {
    pub sub_id: i64,
    pub kode: String,
    pub uraian: String,
    pub jumlah_item: i64,
    pub nilai: f64,
}

#[derive(Debug, Serialize)]
pub struct Rinci {
    pub jenis: &'static str,
    pub jenjang: Vec<Jenjang>,
    /// Kode barang untuk rekening, atau rekening untuk kode barang, menurut SHS
    pub terkait: Vec<Terkait>,
    pub jumlah_shs: usize,
    /// Paling banyak `BATAS_SHS`
    pub shs: Vec<ShsRingkas>,
    pub pemakai: Vec<Pemakai>,
}

fn baca_shs(conn: &Connection, tahun_id: i64) -> Hasil<Vec<ShsRingkas>> {
    let mut rekening = HashMap::<i64, Vec<String>>::new();
    let mut stmt = conn.prepare(
        "SELECT sr.shs_id, sr.kode_rekening FROM shs_rekening sr
         JOIN shs s ON s.id = sr.shs_id WHERE s.tahun_anggaran_id = ?1 ORDER BY sr.id",
    )?;
    for b in stmt.query_map([tahun_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (id, kode) = b?;
        rekening.entry(id).or_default().push(kode);
    }
    conn.prepare(
        "SELECT id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, kode_kelompok, kode_rekening
         FROM shs WHERE tahun_anggaran_id = ?1 ORDER BY uraian, spesifikasi, id",
    )?
    .query_map([tahun_id], |r| {
        let id = r.get(0)?;
        let kode: String = r.get(3)?;
        let utama: Option<String> = r.get(9)?;
        let kelompok = r.get::<_, Option<String>>(8)?.filter(|k| !k.trim().is_empty()).or_else(|| {
            let bagian: Vec<&str> = kode.split('.').collect();
            (bagian.len() >= TINGKAT_KELOMPOK).then(|| bagian[..TINGKAT_KELOMPOK].join("."))
        });
        Ok(ShsRingkas {
            id,
            jenis: r.get(1)?,
            sumber: r.get(2)?,
            uraian: r.get(4)?,
            spesifikasi: r.get(5)?,
            satuan: r.get(6)?,
            harga: r.get(7)?,
            rekening: rekening.remove(&id).unwrap_or_else(|| utama.into_iter().collect()),
            kelompok,
            kode,
        })
    })?
    .collect()
}

struct Item {
    sub_id: i64,
    rekening: String,
    shs_id: Option<i64>,
    nilai: f64,
}

fn baca_item(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Item>> {
    conn.prepare(
        "SELECT ask.id, r.kode, i.shs_id,
                i.volume * COALESCE(i.koef2, 1) * COALESCE(i.koef3, 1) * COALESCE(i.koef4, 1)
                    * i.harga * (1 + i.ppn / 100.0)
         FROM rincian_item i
         JOIN rincian_keterangan k ON k.id = i.rincian_keterangan_id
         JOIN rincian_pengelompokan p ON p.id = k.rincian_pengelompokan_id
         JOIN rincian_rekening rr ON rr.id = p.rincian_rekening_id
         JOIN rekening r ON r.id = rr.rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         JOIN anggaran a ON a.id = ask.anggaran_id
         WHERE a.tahun_anggaran_id = ?1",
    )?
    .query_map([tahun_id], |r| {
        Ok(Item { sub_id: r.get(0)?, rekening: r.get(1)?, shs_id: r.get(2)?, nilai: r.get(3)? })
    })?
    .collect()
}

/// Seluruh pohon kode, urut menurut kode. Induk yang tidak tercatat ikut dibuat.
pub fn pohon(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Simpul>> {
    let kamus = Kamus::muat_semua(conn, nama_tahun::dari_tahun_id(conn, tahun_id)?)?;
    let mut simpul = BTreeMap::<Kunci, Simpul>::new();
    let mut tambah = |kode: &str| -> Option<Kunci> {
        let k = kunci(kode)?;
        let bagian: Vec<&str> = kode.trim().split('.').collect();
        for n in 1..=k.len() {
            simpul.entry(k[..n].to_vec()).or_insert_with(|| {
                let kode = bagian[..n].join(".");
                Simpul {
                    nama: kamus.nama(&kode).map(String::from),
                    level: n,
                    jenis: jenis(&k),
                    jumlah_shs: 0,
                    nilai: 0.0,
                    kode,
                }
            });
        }
        Some(k)
    };

    for sql in ["SELECT kode FROM rekening ORDER BY kode", "SELECT kode FROM kode_barang ORDER BY kode"] {
        for kode in conn.prepare(sql)?.query_map([], |r| r.get::<_, String>(0))? {
            let kode = kode?;
            if kode_sah(&kode) {
                tambah(&kode);
            }
        }
    }
    let mut jumlah = HashMap::<Kunci, i64>::new();
    for s in baca_shs(conn, tahun_id)? {
        // Satu item dihitung sekali di tiap simpul, walau punya beberapa rekening di bawahnya
        let mut dilewati = BTreeSet::new();
        for k in s.kelompok.iter().chain(&s.rekening).filter(|k| kode_sah(k)).filter_map(|kode| tambah(kode)) {
            dilewati.extend((1..=k.len()).map(|n| k[..n].to_vec()));
        }
        for k in dilewati {
            *jumlah.entry(k).or_default() += 1;
        }
    }
    let mut nilai = HashMap::<Kunci, f64>::new();
    for i in baca_item(conn, tahun_id)? {
        if let Some(k) = tambah(&i.rekening) {
            for n in 1..=k.len() {
                *nilai.entry(k[..n].to_vec()).or_default() += i.nilai;
            }
        }
    }
    for (k, s) in &mut simpul {
        s.jumlah_shs = jumlah.get(k).copied().unwrap_or(0);
        s.nilai = nilai.get(k).copied().unwrap_or(0.0);
    }
    Ok(simpul.into_values().collect())
}

/// Semua yang terhubung dengan satu kode di tingkat mana pun.
pub fn rinci(conn: &Connection, tahun_id: i64, kode: &str) -> Hasil<Option<Rinci>> {
    let Some(k) = kunci(kode) else { return Ok(None) };
    let kamus = Kamus::muat_semua(conn, nama_tahun::dari_tahun_id(conn, tahun_id)?)?;
    let di_bawah = |lain: &str| kunci(lain).is_some_and(|l| l.starts_with(&k));
    let rekening = jenis(&k) == "rekening";

    let shs: Vec<ShsRingkas> = baca_shs(conn, tahun_id)?
        .into_iter()
        .filter(|s| s.kelompok.iter().chain(&s.rekening).any(|x| di_bawah(x)))
        .collect();

    let mut hitung = BTreeMap::<Kunci, (String, i64)>::new();
    for s in &shs {
        let seberang: Vec<&String> =
            if rekening { s.kelompok.iter().collect() } else { s.rekening.iter().collect() };
        let unik: BTreeMap<Kunci, &String> =
            seberang.into_iter().filter_map(|x| Some((kunci(x)?, x))).collect();
        for (k, x) in unik {
            hitung.entry(k).or_insert_with(|| (x.clone(), 0)).1 += 1;
        }
    }
    let mut terkait: Vec<Terkait> = hitung
        .into_values()
        .map(|(kode, jumlah_shs)| Terkait { nama: kamus.nama(&kode).map(String::from), kode, jumlah_shs })
        .collect();
    terkait.sort_by_key(|t| std::cmp::Reverse(t.jumlah_shs));

    let id_shs: BTreeSet<i64> = shs.iter().map(|s| s.id).collect();
    let mut per_sub = BTreeMap::<i64, (i64, f64)>::new();
    for i in baca_item(conn, tahun_id)? {
        let kena = if rekening { di_bawah(&i.rekening) } else { i.shs_id.is_some_and(|id| id_shs.contains(&id)) };
        if kena {
            let p = per_sub.entry(i.sub_id).or_default();
            p.0 += 1;
            p.1 += i.nilai;
        }
    }
    let tahun = nama_tahun::dari_tahun_id(conn, tahun_id)?;
    let mut pemakai = Vec::new();
    for (sub_id, (jumlah_item, nilai)) in per_sub {
        pemakai.push(conn.query_row(
            &format!(
                "SELECT m.kode, {} FROM anggaran_sub_kegiatan ask
                 JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id WHERE ask.id = ?1",
                nama_tahun::uraian("master_sub_kegiatan", "m", "?2")
            ),
            params![sub_id, tahun],
            |r| Ok(Pemakai { sub_id, kode: r.get(0)?, uraian: r.get(1)?, jumlah_item, nilai }),
        )?);
    }
    pemakai.sort_by(|a, b| a.kode.cmp(&b.kode));

    Ok(Some(Rinci {
        jenis: jenis(&k),
        jenjang: kamus.jenjang(kode),
        terkait,
        jumlah_shs: shs.len(),
        shs: shs.into_iter().take(BATAS_SHS).collect(),
        pemakai,
    }))
}

/// Cari item SHS menurut uraian, spesifikasi, atau kode. Semua kata harus ada.
pub fn cari_shs(conn: &Connection, tahun_id: i64, kata: &str) -> Hasil<Vec<ShsRingkas>> {
    let kata: Vec<String> = kata.to_lowercase().split_whitespace().map(String::from).collect();
    if kata.is_empty() {
        return Ok(Vec::new());
    }
    Ok(baca_shs(conn, tahun_id)?
        .into_iter()
        .filter(|s| {
            let teks = format!("{} {} {}", s.uraian, s.spesifikasi.as_deref().unwrap_or(""), s.kode).to_lowercase();
            kata.iter().all(|k| teks.contains(k))
        })
        .take(BATAS_SHS)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        super::super::rekening::pasang_katalog(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2027), (2028);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1);
             INSERT INTO kode_barang (kode, uraian) VALUES ('1.1.12.01.03.0001', 'Alat Tulis Kantor');
             INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, kode_kelompok, uraian, satuan, harga) VALUES
                (1, 1, 'resmi', '1.1.12.01.03.0001.00001', '1.1.12.01.03.0001', 'Pensil', 'Buah', 1000),
                (2, 1, 'resmi', '1.1.12.01.03.0001.00002', NULL, 'Album foto', 'Buah', 2000),
                (3, 2, 'resmi', '1.1.12.01.03.0001.00001', NULL, 'Pensil tahun lain', 'Buah', 1000);
             INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES
                (1, '5.1.02.01.001.00024'), (1, '5.1.02.01.001.00036'), (2, '5.1.02.01.001.00024');
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian) VALUES (1, '1.1.1', 'S1');
             INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id) VALUES (1, 1);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id)
                SELECT 1, id FROM rekening WHERE kode = '5.1.02.01.001.00024';
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (1, 'ATK');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'ATK');
             INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, volume, satuan, harga)
                VALUES (1, 1, 'Pensil', 10, 'Buah', 1000), (1, NULL, 'Lain', 1, 'Buah', 500);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn satu_pohon_untuk_rekening_dan_barang() {
        let p = pohon(&db(), 1).unwrap();
        let cari = |kode: &str| p.iter().find(|s| s.kode == kode).unwrap();
        assert_eq!((cari("1").nama.as_deref(), cari("1").jenis, cari("1").jumlah_shs), (Some("Aset"), "barang", 2));
        assert_eq!(cari("1.1.12.01.03.0001").nama.as_deref(), Some("Alat Tulis Kantor"));
        // Pensil punya dua rekening, tetapi tetap satu item
        assert_eq!((cari("5.1.02.01.001").jumlah_shs, cari("5.1.02.01.001").nilai), (2, 10_500.0));
        assert_eq!(cari("5.1.02.01.001.00036").jumlah_shs, 1);
        assert_eq!(p[0].kode, "1");
    }

    #[test]
    fn nama_induk_barang_dari_daftar_kodefikasi() {
        let conn = db();
        // SHS berisi kode yang tidak ada di daftar, dan nama yang diisi sendiri
        conn.execute_batch(
            "INSERT INTO kode_barang (kode, uraian) VALUES ('1.1.12.01.03', 'Nama sendiri'), ('1.9.01', 'Uji');",
        )
        .unwrap();
        let p = pohon(&conn, 1).unwrap();
        let nama = |kode: &str| p.iter().find(|s| s.kode == kode).unwrap().nama.as_deref();
        assert_eq!(nama("1.1"), Some("Aset Lancar"));
        assert_eq!(nama("1.1.12"), Some("Persediaan"));
        assert_eq!(nama("1.1.12.01"), Some("Barang Pakai Habis"));
        assert_eq!(nama("1.1.12.01.03"), Some("Nama sendiri"));
        assert_eq!(nama("1.9"), None);
        let j = rinci(&conn, 1, "1.3.02.05").unwrap().unwrap().jenjang;
        let j: Vec<_> = j.iter().map(|j| j.uraian.as_deref().unwrap()).collect();
        assert_eq!(j, ["Aset", "Aset Tetap", "Peralatan dan Mesin", "Alat Kantor dan Rumah Tangga"]);
    }

    #[test]
    fn harga_yang_tercatat_sebagai_kode_tidak_tampil() {
        let conn = db();
        let sebelum = pohon(&conn, 1).unwrap().len();
        conn.execute_batch(
            "INSERT INTO rekening (kode, uraian, level) VALUES ('45000', 'Belanja', 1);
             INSERT INTO kode_barang (kode, uraian) VALUES ('12', '1.1.12');
             INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (1, '7500'), (1, '1234.5');",
        )
        .unwrap();
        assert_eq!(pohon(&conn, 1).unwrap().len(), sebelum);
    }

    #[test]
    fn hubungan_dibaca_dari_shs() {
        let conn = db();
        let r = rinci(&conn, 1, "5.1.02.01.001.00024").unwrap().unwrap();
        assert_eq!(r.terkait.len(), 1);
        assert_eq!((r.terkait[0].kode.as_str(), r.terkait[0].jumlah_shs), ("1.1.12.01.03.0001", 2));
        assert_eq!((r.pemakai[0].jumlah_item, r.pemakai[0].nilai), (2, 10_500.0));

        let b = rinci(&conn, 1, "1.1.12.01.03.0001").unwrap().unwrap();
        let kode: Vec<_> = b.terkait.iter().map(|t| (t.kode.as_str(), t.jumlah_shs)).collect();
        assert_eq!(kode, [("5.1.02.01.001.00024", 2), ("5.1.02.01.001.00036", 1)]);
        // Hanya item yang tertaut ke SHS yang bisa dilacak dari kode barang
        assert_eq!((b.jumlah_shs, b.pemakai[0].jumlah_item), (2, 1));
        assert!(rinci(&conn, 1, "bukan kode").unwrap().is_none());
    }

    #[test]
    fn cari_shs_menurut_kata() {
        let conn = db();
        let nama = |kata: &str| cari_shs(&conn, 1, kata).unwrap().into_iter().map(|s| s.uraian).collect::<Vec<_>>();
        assert_eq!(nama("pensil"), ["Pensil"]);
        assert_eq!(nama("foto album"), ["Album foto"]);
        assert!(nama(" ").is_empty());
    }
}
