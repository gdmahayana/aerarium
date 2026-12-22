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
    // Reset semua ke tidak aktif
    conn.execute("UPDATE tahun_anggaran SET aktif = 0", [])
        .map_err(|e| e.to_string())?;

    // Set yang dipilih jadi aktif
    conn.execute(
        "UPDATE tahun_anggaran SET aktif = 1 WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;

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
        "DELETE FROM jejak_rekam WHERE anggaran_id IN (SELECT id FROM anggaran WHERE tahun_anggaran_id = ?1)",
        "DELETE FROM anggaran WHERE tahun_anggaran_id = ?1",
        "DELETE FROM sumber_dana WHERE tahun_anggaran_id = ?1",
        "DELETE FROM tahun_anggaran WHERE id = ?1",
    ] {
        tx.execute(sql, rusqlite::params![id]).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}
