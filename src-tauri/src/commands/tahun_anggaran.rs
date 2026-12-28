use rusqlite::Connection;
use crate::models::tahun_anggaran::{TahunAnggaran, TambahTahunAnggaranInput};

pub fn get_all(conn: &Connection) -> Result<Vec<TahunAnggaran>, String> {
    let mut stmt = conn
        .prepare("SELECT id, tahun, aktif, created_at FROM tahun_anggaran ORDER BY tahun DESC")
        .map_err(|e| e.to_string())?;

    let result = stmt
        .query_map([], |row| {
            Ok(TahunAnggaran {
                id: row.get(0)?,
                tahun: row.get(1)?,
                aktif: row.get::<_, i32>(2)? == 1,
                created_at: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(result)
}

pub fn tambah(conn: &Connection, input: TambahTahunAnggaranInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO tahun_anggaran (tahun) VALUES (?1)",
        rusqlite::params![input.tahun],
    )
    .map_err(|e| format!("Gagal tambah tahun anggaran: {}", e))?;

    Ok(conn.last_insert_rowid())
}

pub fn set_aktif(conn: &Connection, id: i64) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let n = tx
        .execute("UPDATE tahun_anggaran SET aktif = (id = ?1)", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    let ada: i64 = tx
        .query_row("SELECT COUNT(*) FROM tahun_anggaran WHERE id = ?1", rusqlite::params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if n == 0 || ada == 0 {
        return Err("Tahun anggaran tidak ditemukan".to_string());
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus(conn: &Connection, id: i64) -> Result<(), String> {
    // Hanya tahun yang masih kosong yang boleh dihapus. Baris `anggaran` sendiri
    // tidak dihitung sebagai isi karena dibuat otomatis saat halaman dibuka.
    let cek = [
        ("sub kegiatan", "SELECT COUNT(*) FROM anggaran_sub_kegiatan t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("surat edaran", "SELECT COUNT(*) FROM surat_edaran t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("penetapan", "SELECT COUNT(*) FROM penetapan t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("uji coba", "SELECT COUNT(*) FROM uji_coba t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("rekam", "SELECT COUNT(*) FROM rekam t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("arsip dokumen lama", "SELECT COUNT(*) FROM arsip_dokumen t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("ancer-ancer", "SELECT COUNT(*) FROM ancer_ancer t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("ekspor SIPD", "SELECT COUNT(*) FROM unggahan_sipd t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("hitungan gaji", "SELECT COUNT(*) FROM hitungan_gaji t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("baris anggaran kas", "SELECT COUNT(*) FROM anggaran_kas t JOIN anggaran a ON a.id = t.anggaran_id WHERE a.tahun_anggaran_id = ?1"),
        ("usulan SHS", "SELECT COUNT(*) FROM usulan_shs WHERE tahun_anggaran_id = ?1"),
        ("SHS", "SELECT COUNT(*) FROM shs WHERE tahun_anggaran_id = ?1"),
    ];
    let mut isi = Vec::new();
    for (nama, sql) in cek {
        let jumlah: i64 = conn
            .query_row(sql, rusqlite::params![id], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        if jumlah > 0 {
            isi.push(format!("{} {}", jumlah, nama));
        }
    }
    if !isi.is_empty() {
        return Err(format!(
            "Tahun anggaran tidak bisa dihapus karena masih memiliki {}",
            isi.join(", ")
        ));
    }

    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for sql in [
        // Tahun sesudahnya bisa mengikuti nama yang dicatat di tahun ini
        "DELETE FROM nama_tahun WHERE tahun = (SELECT tahun FROM tahun_anggaran WHERE id = ?1)
            AND tahun = (SELECT MAX(tahun) FROM tahun_anggaran)",
        "DELETE FROM jejak_rekam WHERE anggaran_id IN (SELECT id FROM anggaran WHERE tahun_anggaran_id = ?1)",
        "DELETE FROM anggaran WHERE tahun_anggaran_id = ?1",
        "DELETE FROM sumber_dana WHERE tahun_anggaran_id = ?1",
        "DELETE FROM tahun_anggaran WHERE id = ?1",
    ] {
        tx.execute(sql, rusqlite::params![id]).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_uji() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn
    }

    #[test]
    fn hapus_tahun_kosong_berhasil() {
        let conn = db_uji();
        conn.execute("INSERT INTO tahun_anggaran (tahun) VALUES (2028)", []).unwrap();
        // get_or_create membuat baris anggaran kosong saat halaman dibuka
        crate::commands::anggaran::get_or_create(&conn, 1).unwrap();
        hapus(&conn, 1).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM tahun_anggaran", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn hapus_tahun_berisi_ditolak() {
        let conn = db_uji();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2028);
             INSERT INTO shs (tahun_anggaran_id, sumber, kode, uraian, satuan, harga)
                VALUES (1, 'resmi', 'X', 'Kertas', 'rim', 50000);",
        ).unwrap();
        let err = hapus(&conn, 1).unwrap_err();
        assert!(err.contains("1 SHS"), "{}", err);
    }
}

#[cfg(test)]
mod tests_aktif {
    use super::*;

    #[test]
    fn set_aktif_hanya_satu() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("INSERT INTO tahun_anggaran (tahun) VALUES (2026), (2027);").unwrap();
        set_aktif(&conn, 2).unwrap();
        set_aktif(&conn, 1).unwrap();
        let aktif: Vec<i64> = conn
            .prepare("SELECT id FROM tahun_anggaran WHERE aktif = 1").unwrap()
            .query_map([], |r| r.get(0)).unwrap()
            .collect::<Result<_, _>>().unwrap();
        assert_eq!(aktif, vec![1]);
        assert!(set_aktif(&conn, 99).is_err());
        // Tahun aktif tetap tidak berubah setelah gagal
        let masih: i64 = conn.query_row("SELECT id FROM tahun_anggaran WHERE aktif = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(masih, 1);
    }
}
