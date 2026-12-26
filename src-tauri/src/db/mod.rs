use rusqlite::{Connection, Error, Result};
use std::path::{Path, PathBuf};

pub(crate) mod migrasi;
mod schema;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ruang_kerja;
#[cfg(test)]
mod tests_pergeseran;
#[cfg(test)]
mod tests_ancer_ancer;
#[cfg(test)]
mod tests_cadangan;

pub(crate) use migrasi::VERSI_TERBARU;

pub fn get_db_path() -> PathBuf {
    let mut path = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("aerarium");
    path.push("aerarium.db");
    path
}

pub fn init_db() -> Result<Connection> {
    let db_path = get_db_path();

    // Buat folder jika belum ada
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    let mut conn = Connection::open(&db_path)?;
    siapkan(&conn, Some(&db_path))?;
    crate::commands::nomenklatur::pasang_katalog_bawaan(&mut conn)?;
    Ok(conn)
}

/// Bawa database ke skema terbaru. Database baru langsung dibuat dengan skema
/// terbaru; database lama dicadangkan dulu, lalu dimigrasikan bertahap.
/// `db_path` None (database in-memory) berarti tanpa cadangan.
pub(crate) fn siapkan(conn: &Connection, db_path: Option<&Path>) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;

    if !tabel_ada(conn, "migrasi")? {
        let tx = conn.unchecked_transaction()?;
        schema::create_tables(&tx)?;
        tx.execute_batch(schema::BIDANG_AWAL)?;
        tx.execute("INSERT INTO migrasi (versi, deskripsi) VALUES (1, 'Initial schema')", [])?;
        for m in migrasi::DAFTAR {
            catat(&tx, m)?;
        }
        return tx.commit();
    }

    let versi = versi_skema(conn)?;
    if versi < migrasi::VERSI_TERBARU {
        if let Some(path) = db_path {
            cadangkan(conn, path, versi)?;
        }
        for m in migrasi::DAFTAR.iter().filter(|m| m.versi > versi) {
            terapkan(conn, m)?;
        }
    }

    schema::create_tables(conn)
}

fn tabel_ada(conn: &Connection, nama: &str) -> Result<bool> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [nama],
        |row| Ok(row.get::<_, i64>(0)? > 0),
    )
}

fn versi_skema(conn: &Connection) -> Result<i64> {
    let tercatat: i64 =
        conn.query_row("SELECT COALESCE(MAX(versi), 0) FROM migrasi", [], |row| row.get(0))?;
    // Build refactor awal mencatat versi 10 tanpa menjalankannya, jadi bentuk
    // tabelnya yang menentukan, bukan catatannya.
    if migrasi::kolom_ada(conn, "rincian_rekening", "dokumen_sub_kegiatan_id")? {
        return Ok(tercatat.min(9));
    }
    // Build lokal Desember 2026 memakai nomor 11 untuk tabel rekam versinya sendiri,
    // jadi migrasi 11 yang sebenarnya belum pernah dijalankan di sana.
    if tabel_ada(conn, "rekam")? && !migrasi::kolom_ada(conn, "rekam", "uji_coba_id")? {
        return Ok(tercatat.min(10));
    }
    Ok(tercatat)
}

fn catat(conn: &Connection, m: &migrasi::Migrasi) -> Result<()> {
    conn.execute(
        "INSERT INTO migrasi (versi, deskripsi) VALUES (?1, ?2)
         ON CONFLICT(versi) DO UPDATE SET deskripsi = excluded.deskripsi, diterapkan_at = CURRENT_TIMESTAMP",
        rusqlite::params![m.versi, m.deskripsi],
    )?;
    Ok(())
}

/// Salin database ke `aerarium.db.bak-vN` di folder yang sama, tanpa menimpa
/// cadangan yang sudah ada.
fn cadangkan(conn: &Connection, db_path: &Path, versi: i64) -> Result<PathBuf> {
    let tujuan = path_kosong(&format!("{}.bak-v{}", db_path.display(), versi));
    conn.execute("VACUUM INTO ?1", [tujuan.to_string_lossy()])?;
    Ok(tujuan)
}

/// `dasar`, atau `dasar-2` dan seterusnya kalau nama itu sudah dipakai.
pub(crate) fn path_kosong(dasar: &str) -> PathBuf {
    let mut tujuan = PathBuf::from(dasar);
    let mut urut = 2;
    while tujuan.exists() {
        tujuan = PathBuf::from(format!("{dasar}-{urut}"));
        urut += 1;
    }
    tujuan
}

/// Jalankan satu migrasi secara utuh: kalau gagal, atau kalau muncul relasi rusak
/// yang sebelumnya tidak ada, semuanya dibatalkan.
fn terapkan(conn: &Connection, m: &migrasi::Migrasi) -> Result<()> {
    // PRAGMA ini diabaikan SQLite di dalam transaksi, jadi harus di luar.
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let hasil = (|| {
        let tx = conn.unchecked_transaction()?;
        let rusak_awal = jumlah_relasi_rusak(&tx)?;
        (m.jalankan)(&tx)?;
        if jumlah_relasi_rusak(&tx)? > rusak_awal {
            return Err(Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
                Some(format!("Migrasi {} dibatalkan: ada relasi data yang rusak", m.versi)),
            ));
        }
        catat(&tx, m)?;
        tx.commit()
    })();
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    hasil
}

fn jumlah_relasi_rusak(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| row.get(0))
}
