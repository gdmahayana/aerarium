use calamine::{open_workbook, DataType, Reader, Xlsx};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::tautan_shs;

#[derive(Debug, Serialize, Deserialize)]
pub struct ShsItem {
    pub id: i64,
    pub jenis: String,
    pub sumber: String,
    pub kode: String,
    pub kode_kelompok: Option<String>,
    pub uraian_kelompok: Option<String>,
    pub id_sipd: Option<String>,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub satuan: String,
    pub harga: f64,
    pub kode_rekening: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportResult {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
    pub kode_barang_inserted: usize,
    pub rekening_inserted: usize,
    /// Item rincian yang baru terhubung ke SHS
    pub item_tertaut: usize,
}

pub fn import_shs_from_excel(
    conn: &Connection,
    file_path: &str,
    tahun_anggaran_id: i64,
    jenis: &str,
) -> Result<ImportResult, String> {
    let mut workbook: Xlsx<_> =
        open_workbook(file_path).map_err(|e| format!("Gagal buka file: {}", e))?;

    let sheet_names = workbook.sheet_names().to_vec();
    let sheet_name = sheet_names
        .first()
        .ok_or("File Excel tidak memiliki sheet")?
        .clone();

    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|e| format!("Gagal baca sheet: {}", e))?;

    // Satu transaksi: file yang gagal di tengah tidak meninggalkan SHS setengah jadi
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let conn: &Connection = &tx;

    let mut result = ImportResult {
        inserted: 0,
        updated: 0,
        skipped: 0,
        kode_barang_inserted: 0,
        rekening_inserted: 0,
        item_tertaut: 0,
    };

    for row in range.rows().skip(1) {
        // Kolom: A=kode_kelompok B=uraian_kelompok C=id_sipd D=kode E=uraian F=spesifikasi G=satuan H=harga I=kode_rekening
        let kode_kelompok = row.get(0).map(|c| c.to_string()).filter(|s| !s.is_empty());
        let uraian_kelompok = row.get(1).map(|c| c.to_string()).filter(|s| !s.is_empty());
        let id_sipd = row.get(2).map(|c| {
            if let Some(f) = c.get_float() {
                (f as i64).to_string()
            } else {
                c.to_string()
            }
        }).filter(|s| !s.is_empty());
        let kode = match row.get(3) {
            Some(c) => c.to_string(),
            None => continue,
        };
        let uraian = match row.get(4) {
            Some(c) => c.to_string(),
            None => continue,
        };
        let spesifikasi = row.get(5).map(|c| c.to_string()).filter(|s| !s.is_empty());
        let satuan = row.get(6).map(|c| c.to_string()).unwrap_or_default();
        let harga = row.get(7).and_then(|c| c.get_float()).unwrap_or(0.0);
        let kode_rekening_raw = row.get(8).map(|c| c.to_string()).filter(|s| !s.is_empty());

        if kode.is_empty() || uraian.is_empty() {
            result.skipped += 1;
            continue;
        }

        // 1. Upsert kode_barang dari kode_kelompok
        if let (Some(kk), Some(uk)) = (&kode_kelompok, &uraian_kelompok) {
            let affected = conn.execute(
                "INSERT INTO kode_barang (kode, uraian) VALUES (?1, ?2)
                 ON CONFLICT(kode) DO UPDATE SET uraian = excluded.uraian",
                rusqlite::params![kk, uk],
            ).map_err(|e| format!("Gagal simpan kode_barang: {}", e))?;
            if affected > 0 {
                result.kode_barang_inserted += 1;
            }
        }

        // Rekening utama = yang pertama dalam list
        let kode_rekening_utama = kode_rekening_raw.as_ref().map(|s| {
            s.split(',').next().unwrap_or("").trim().to_string()
        }).filter(|s| !s.is_empty());

        // 2. Upsert shs. SHS yang sama dikenali dari id_sipd; tanpa id_sipd, dari kode dan
        // isinya, supaya impor ulang memperbarui harga dan bukan menggandakan.
        let ada: Option<i64> = match &id_sipd {
            Some(sid) => conn.query_row(
                "SELECT id FROM shs WHERE id_sipd = ?1 AND tahun_anggaran_id = ?2",
                rusqlite::params![sid, tahun_anggaran_id],
                |row| row.get(0),
            ),
            None => conn.query_row(
                "SELECT id FROM shs WHERE tahun_anggaran_id = ?1 AND kode = ?2 AND sumber = 'resmi' AND jenis = ?3
                    AND id_sipd IS NULL AND uraian = ?4 AND spesifikasi IS ?5 AND satuan = ?6
                 ORDER BY id LIMIT 1",
                rusqlite::params![tahun_anggaran_id, kode, jenis, uraian, spesifikasi, satuan],
                |row| row.get(0),
            ),
        }.optional().map_err(|e| format!("Gagal mencari shs: {}", e))?;
        let shs_id: i64 = if let Some(id) = ada {
            conn.execute(
                "UPDATE shs SET kode=?1, kode_kelompok=?2, uraian_kelompok=?3,
                  uraian=?4, spesifikasi=?5, satuan=?6, harga=?7, kode_rekening=?8
                  WHERE id=?9",
                rusqlite::params![kode, kode_kelompok, uraian_kelompok, uraian,
                    spesifikasi, satuan, harga, kode_rekening_utama, id],
            ).map_err(|e| format!("Gagal update shs: {}", e))?;
            result.updated += 1;
            // Hapus rekening lama sebelum insert baru
            conn.execute("DELETE FROM shs_rekening WHERE shs_id = ?1", rusqlite::params![id])
                .map_err(|e| format!("Gagal update shs_rekening: {}", e))?;
            id
        } else {
            conn.execute(
                "INSERT INTO shs (tahun_anggaran_id, jenis, sumber, kode, kode_kelompok,
                  uraian_kelompok, id_sipd, uraian, spesifikasi, satuan, harga, kode_rekening)
                  VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                rusqlite::params![tahun_anggaran_id, jenis, "resmi", kode, kode_kelompok,
                    uraian_kelompok, id_sipd, uraian, spesifikasi, satuan, harga, kode_rekening_utama],
            ).map_err(|e| format!("Gagal insert shs: {}", e))?;
            result.inserted += 1;
            conn.last_insert_rowid()
        };

        // 3. Insert semua kode_rekening ke shs_rekening
        if let Some(ref rekening_str) = kode_rekening_raw {
            for kr in rekening_str.split(',') {
                let kr = kr.trim();
                if kr.is_empty() { continue; }
                conn.execute(
                    "INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (?1, ?2)",
                    rusqlite::params![shs_id, kr],
                ).map_err(|e| format!("Gagal insert shs_rekening: {}", e))?;
                result.rekening_inserted += 1;
            }
        }
    }

    // 4. Populate tabel rekening dari shs_rekening yang baru diinsert
    populate_rekening_dari_shs(conn)?;

    // 5. Hubungkan item rincian yang sudah ada
    result.item_tertaut = tautan_shs::cocokkan_tahun(conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(result)
}

fn populate_rekening_dari_shs(conn: &rusqlite::Connection) -> Result<(), String> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT kode_rekening FROM shs_rekening WHERE kode_rekening IS NOT NULL AND kode_rekening != ''"
    ).map_err(|e| e.to_string())?;
    let kode_list: Vec<String> = stmt.query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    for kode in kode_list {
        let segmen: Vec<&str> = kode.split('.').collect();
        for i in 1..=segmen.len() {
            let kode_parent = segmen[..i].join(".");
            super::rekening::simpan(conn, &kode_parent, "").map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn tambah_shs_manual(conn: &Connection, tahun_anggaran_id: i64, jenis: &str, sumber: &str, kode: &str, uraian: &str, spesifikasi: Option<&str>, satuan: &str, harga: f64, kode_rekening: Option<&str>) -> Result<i64, String> {
    // Rekening utama = yang pertama
    let kode_rek_utama = kode_rekening.map(|s| s.split(',').next().unwrap_or("").trim().to_string()).filter(|s| !s.is_empty());
    conn.execute(
        "INSERT INTO shs (tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rekening) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rek_utama],
    ).map_err(|e| e.to_string())?;
    let shs_id = conn.last_insert_rowid();
    // Insert semua kode rekening ke shs_rekening
    if let Some(rek_str) = kode_rekening {
        for kr in rek_str.split(',') {
            let kr = kr.trim();
            if kr.is_empty() { continue; }
            conn.execute(
                "INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (?1, ?2)",
                rusqlite::params![shs_id, kr],
            ).map_err(|e| e.to_string())?;
        }
    }
    tautan_shs::cocokkan_tahun(conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
    Ok(shs_id)
}

pub fn get_shs(conn: &Connection, tahun_anggaran_id: i64) -> Result<Vec<ShsItem>, String> {
    let mut stmt = conn
        .prepare("SELECT s.id, s.jenis, s.sumber, s.kode, s.kode_kelompok, s.uraian_kelompok, s.id_sipd, s.uraian, s.spesifikasi, s.satuan, s.harga, COALESCE((SELECT GROUP_CONCAT(sr.kode_rekening, ', ') FROM shs_rekening sr WHERE sr.shs_id = s.id), s.kode_rekening) FROM shs s WHERE s.tahun_anggaran_id = ?1 ORDER BY s.jenis, s.kode")
        .map_err(|e| e.to_string())?;

    let result = stmt
        .query_map(rusqlite::params![tahun_anggaran_id], |row| {
            Ok(ShsItem {
                id: row.get(0)?,
                jenis: row.get(1)?,
                sumber: row.get(2)?,
                kode: row.get(3)?,
                kode_kelompok: row.get(4)?,
                uraian_kelompok: row.get(5)?,
                id_sipd: row.get(6)?,
                uraian: row.get(7)?,
                spesifikasi: row.get(8)?,
                satuan: row.get(9)?,
                harga: row.get(10)?,
                kode_rekening: row.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(result)
}

pub fn get_kode_barang(conn: &Connection) -> Result<Vec<(i64, String, String)>, String> {
    let mut stmt = conn
        .prepare("SELECT id, kode, uraian FROM kode_barang ORDER BY kode")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

/// Cari SHS yang memuat semua kata di `query`; kalau tidak ada, yang memuat sedikitnya
/// separuhnya. `sumber` "semua" mencari di SHS resmi dan rencana. SHS untuk
/// `kode_rekening` tampil lebih dulu.
pub fn search_shs(
    conn: &Connection, tahun_anggaran_id: i64, query: &str, sumber: &str, kode_rekening: Option<&str>, limit: i64,
) -> Result<Vec<ShsItem>, String> {
    let query = query.to_lowercase();
    let kata: Vec<String> = query.split_whitespace().take(12).map(|k| format!("%{k}%")).collect();
    if kata.is_empty() {
        return Ok(Vec::new());
    }
    let skor = (0..kata.len()).map(|i| format!("(teks LIKE ?{})", i + 7)).collect::<Vec<_>>().join(" + ");
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM (
            SELECT *, {skor} AS skor FROM (
                SELECT s.id, s.jenis, s.sumber, s.kode, s.kode_kelompok, s.uraian_kelompok, s.id_sipd, s.uraian,
                    s.spesifikasi, s.satuan, s.harga, s.kode_rekening,
                    LOWER(s.uraian || ' ' || s.kode || ' ' || COALESCE(s.spesifikasi, '')) AS teks
                FROM shs s WHERE s.tahun_anggaran_id = ?1 AND (?2 = 'semua' OR s.sumber = ?2)
            )
         ) c
         WHERE skor >= ?3
         ORDER BY skor DESC,
            (c.kode_rekening = ?4 OR EXISTS (SELECT 1 FROM shs_rekening sr WHERE sr.shs_id = c.id AND sr.kode_rekening = ?4)) DESC,
            c.sumber = 'resmi' DESC,
            LOWER(c.uraian) LIKE ?5 DESC,
            c.uraian, c.harga
         LIMIT ?6"
    )).map_err(|e| e.to_string())?;

    let rekening = kode_rekening.unwrap_or("");
    let awalan = format!("{}%", query.trim());
    let mut cari = |minimal: usize| -> rusqlite::Result<Vec<ShsItem>> {
        let minimal = minimal as i64;
        let mut isian: Vec<&dyn rusqlite::ToSql> =
            vec![&tahun_anggaran_id, &sumber, &minimal, &rekening, &awalan, &limit];
        isian.extend(kata.iter().map(|k| k as &dyn rusqlite::ToSql));
        stmt.query_map(isian.as_slice(), |row| Ok(ShsItem {
            id: row.get(0)?, jenis: row.get(1)?, sumber: row.get(2)?,
            kode: row.get(3)?, kode_kelompok: row.get(4)?, uraian_kelompok: row.get(5)?,
            id_sipd: row.get(6)?, uraian: row.get(7)?, spesifikasi: row.get(8)?,
            satuan: row.get(9)?, harga: row.get(10)?, kode_rekening: row.get(11)?,
        }))?.collect()
    };
    let mut hasil = cari(kata.len()).map_err(|e| e.to_string())?;
    if hasil.is_empty() && kata.len() > 1 {
        hasil = cari(kata.len().div_ceil(2)).map_err(|e| e.to_string())?;
    }
    Ok(hasil)
}

pub fn get_shs_rekening(conn: &Connection, shs_id: i64) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT kode_rekening FROM shs_rekening WHERE shs_id = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![shs_id], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2030, 1);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'Sub A');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1.02', 'Barang', 3);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id) VALUES (1, 1, 1);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'b');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'b');
            INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, harga) VALUES (1, 'Honor', 'Kali', 100);
        ").unwrap();
        conn
    }

    /// File SHS berformat ekspor SIPD: satu baris Honor, satu baris Sewa tanpa ID.
    fn file(nama: &str, harga: f64) -> String {
        let mut buku = rust_xlsxwriter::Workbook::new();
        let lembar = buku.add_worksheet();
        for (baris, id, uraian) in [(1, "77", "Honor"), (2, "", "Sewa")] {
            for (kolom, isi) in ["1", "Kelompok", id, "K.1", uraian, "", "Kali"].iter().enumerate() {
                lembar.write(baris, kolom as u16, *isi).unwrap();
            }
            lembar.write(baris, 7, harga).unwrap();
            lembar.write(baris, 8, "5.1.02, 5.1.03").unwrap();
        }
        lembar.write(0, 0, "Kode").unwrap();
        let path = std::env::temp_dir().join(format!("aerarium-{}-{nama}.xlsx", std::process::id()));
        buku.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn impor_menghubungkan_item_lama_dan_impor_ulang_memperbarui_harga() {
        let conn = db();
        let path = file("shs", 100.0);
        let h = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap();
        assert_eq!((h.inserted, h.updated, h.item_tertaut), (2, 0, 1));
        assert!(tautan_shs::get_selisih_harga(&conn, 1).unwrap().is_empty());

        let path = file("shs", 120.0);
        let h = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((h.inserted, h.updated, h.item_tertaut), (0, 2, 0));
        let s = tautan_shs::get_selisih_harga(&conn, 1).unwrap();
        assert_eq!((s.len(), s[0].harga_item, s[0].harga_shs), (1, 100.0, 120.0));
    }

    #[test]
    fn pencarian_per_kata_dan_mendahulukan_rekening_yang_sama() {
        let conn = db();
        conn.execute_batch("
            INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rekening) VALUES
                (1, 1, 'rencana', 'a', 'Kertas HVS', 'A4 70 gram', 'Rim', 1, '5.1.02'),
                (2, 1, 'resmi', 'b', 'Kertas HVS', 'F4', 'Rim', 1, '5.2'),
                (3, 1, 'resmi', 'c', 'Kertas Buffalo', NULL, 'Pak', 1, '5.1.02');
        ").unwrap();
        let cari = |q: &str, sumber: &str| -> Vec<i64> {
            search_shs(&conn, 1, q, sumber, Some("5.1.02"), 10).unwrap().iter().map(|s| s.id).collect()
        };
        assert_eq!(cari("hvs kertas", "semua"), [1, 2]);
        assert_eq!(cari("a4 kertas", "semua"), [1]);
        assert_eq!(cari("kertas", "resmi"), [3, 2]);
        // Tidak ada yang memuat semua kata
        assert_eq!(cari("kertas buffalo merah", "semua"), [3]);
        assert!(cari(" ", "semua").is_empty());
    }
}
