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
    let hitung = |sql: &str| -> Result<i64, String> {
        conn.query_row(sql, rusqlite::params![id], |row| row.get(0))
            .map_err(|e| e.to_string())
    };

    let sub_kegiatan = hitung(
        "SELECT COUNT(*) FROM anggaran_sub_kegiatan ask
         JOIN anggaran a ON a.id = ask.anggaran_id
         WHERE a.tahun_anggaran_id = ?1",
    )?;
    let surat_edaran = hitung(
        "SELECT COUNT(*) FROM surat_edaran se
         JOIN anggaran a ON a.id = se.anggaran_id
         WHERE a.tahun_anggaran_id = ?1",
    )?;
    let penetapan = hitung(
        "SELECT COUNT(*) FROM penetapan p
         JOIN anggaran a ON a.id = p.anggaran_id
         WHERE a.tahun_anggaran_id = ?1",
    )?;
    let shs = hitung("SELECT COUNT(*) FROM shs WHERE tahun_anggaran_id = ?1")?;
    let sumber_dana = hitung("SELECT COUNT(*) FROM sumber_dana WHERE tahun_anggaran_id = ?1")?;
    let rekam = hitung(
        "SELECT COUNT(*) FROM rekam r
         JOIN anggaran a ON a.id = r.anggaran_id
         WHERE a.tahun_anggaran_id = ?1",
    )?;

    let mut isi = Vec::new();
    if sub_kegiatan > 0 { isi.push(format!("{} sub kegiatan", sub_kegiatan)); }
    if surat_edaran > 0 { isi.push(format!("{} surat edaran", surat_edaran)); }
    if penetapan > 0 { isi.push(format!("{} penetapan", penetapan)); }
    if shs > 0 { isi.push(format!("{} item SHS", shs)); }
    if sumber_dana > 0 { isi.push(format!("{} sumber dana", sumber_dana)); }
    if rekam > 0 { isi.push(format!("{} rekam", rekam)); }
    if !isi.is_empty() {
        return Err(format!(
            "Tahun anggaran tidak bisa dihapus karena masih berisi {}",
            isi.join(", ")
        ));
    }

    // Baris anggaran kosong dibuat otomatis oleh get_or_create — ikut dihapus.
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM jejak_rekam WHERE anggaran_id IN
            (SELECT id FROM anggaran WHERE tahun_anggaran_id = ?1)",
        rusqlite::params![id],
    ).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM anggaran WHERE tahun_anggaran_id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM tahun_anggaran WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(())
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
        assert!(err.contains("1 item SHS"), "{}", err);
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
