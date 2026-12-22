use rusqlite::{Connection, Result, params};
use crate::models::kegiatan::{
    MasterProgram, TambahMasterProgramInput,
    MasterKegiatan, TambahMasterKegiatanInput,
    MasterSubKegiatan, TambahMasterSubKegiatanInput,
    AnggaranSubKegiatan, TambahAnggaranSubKegiatanInput,
};

// =====================
// Master Program
// =====================

pub fn get_master_program(conn: &Connection) -> Result<Vec<MasterProgram>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, kode, uraian, aktif, created_at FROM master_program ORDER BY kode"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |row| {
        Ok(MasterProgram {
            id: row.get(0)?,
            kode: row.get(1)?,
            uraian: row.get(2)?,
            aktif: row.get::<_, i64>(3)? == 1,
            created_at: row.get(4)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn tambah_master_program(conn: &Connection, input: TambahMasterProgramInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO master_program (kode, uraian) VALUES (?1, ?2)",
        params![input.kode, input.uraian],
    ).map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn toggle_master_program(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE master_program SET aktif = CASE WHEN aktif = 1 THEN 0 ELSE 1 END WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_master_program(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM master_program WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

// =====================
// Master Kegiatan
// =====================

pub fn get_master_kegiatan(conn: &Connection, master_program_id: i64) -> Result<Vec<MasterKegiatan>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, master_program_id, kode, uraian, aktif, created_at FROM master_kegiatan WHERE master_program_id = ?1 ORDER BY kode"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![master_program_id], |row| {
        Ok(MasterKegiatan {
            id: row.get(0)?,
            master_program_id: row.get(1)?,
            kode: row.get(2)?,
            uraian: row.get(3)?,
            aktif: row.get::<_, i64>(4)? == 1,
            created_at: row.get(5)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn tambah_master_kegiatan(conn: &Connection, input: TambahMasterKegiatanInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (?1, ?2, ?3)",
        params![input.master_program_id, input.kode, input.uraian],
    ).map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn toggle_master_kegiatan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE master_kegiatan SET aktif = CASE WHEN aktif = 1 THEN 0 ELSE 1 END WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_master_kegiatan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM master_kegiatan WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

// =====================
// Master Sub Kegiatan
// =====================

pub fn get_master_sub_kegiatan(conn: &Connection, master_kegiatan_id: i64) -> Result<Vec<MasterSubKegiatan>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, master_kegiatan_id, kode, uraian, aktif, created_at, kinerja, indikator, satuan FROM master_sub_kegiatan WHERE master_kegiatan_id = ?1 ORDER BY kode"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![master_kegiatan_id], |row| {
        Ok(MasterSubKegiatan {
            id: row.get(0)?,
            master_kegiatan_id: row.get(1)?,
            kode: row.get(2)?,
            uraian: row.get(3)?,
            aktif: row.get::<_, i64>(4)? == 1,
            created_at: row.get(5)?,
            kinerja: row.get(6)?,
            indikator: row.get(7)?,
            satuan: row.get(8)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn get_master_sub_kegiatan_aktif(conn: &Connection) -> Result<Vec<MasterSubKegiatan>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, master_kegiatan_id, kode, uraian, aktif, created_at, kinerja, indikator, satuan FROM master_sub_kegiatan WHERE aktif = 1 ORDER BY kode"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |row| {
        Ok(MasterSubKegiatan {
            id: row.get(0)?,
            master_kegiatan_id: row.get(1)?,
            kode: row.get(2)?,
            uraian: row.get(3)?,
            aktif: row.get::<_, i64>(4)? == 1,
            created_at: row.get(5)?,
            kinerja: row.get(6)?,
            indikator: row.get(7)?,
            satuan: row.get(8)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn tambah_master_sub_kegiatan(conn: &Connection, input: TambahMasterSubKegiatanInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian) VALUES (?1, ?2, ?3)",
        params![input.master_kegiatan_id, input.kode, input.uraian],
    ).map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn update_kinerja_sub_kegiatan(conn: &Connection, id: i64, kinerja: &str, indikator: &str, satuan: &str) -> Result<(), String> {
    conn.execute(
        "UPDATE master_sub_kegiatan SET kinerja = NULLIF(TRIM(?1), ''), indikator = NULLIF(TRIM(?2), ''),
            satuan = NULLIF(TRIM(?3), '') WHERE id = ?4",
        params![kinerja, indikator, satuan, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn toggle_master_sub_kegiatan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE master_sub_kegiatan SET aktif = CASE WHEN aktif = 1 THEN 0 ELSE 1 END WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_master_sub_kegiatan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM master_sub_kegiatan WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

// =====================
// Dokumen Sub Kegiatan
// =====================

pub fn get_anggaran_sub_kegiatan(conn: &Connection, anggaran_id: i64) -> Result<Vec<AnggaranSubKegiatan>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id, lokasi, waktu_pelaksanaan, keluaran, target_keluaran, bebas_shs, created_at
         FROM anggaran_sub_kegiatan WHERE anggaran_id = ?1 ORDER BY id"
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![anggaran_id], |row| {
        Ok(AnggaranSubKegiatan {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            master_sub_kegiatan_id: row.get(2)?,
            pagu: row.get(3)?,
            sumber_dana_id: row.get(4)?,
            lokasi: row.get(5)?,
            waktu_pelaksanaan: row.get(6)?,
            keluaran: row.get(7)?,
            target_keluaran: row.get(8)?,
            bebas_shs: row.get::<_, i64>(9)? != 0,
            created_at: row.get(10)?,
        })
    }).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn tambah_anggaran_sub_kegiatan(conn: &Connection, input: TambahAnggaranSubKegiatanInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO anggaran_sub_kegiatan
            (anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id, lokasi, waktu_pelaksanaan, keluaran, target_keluaran, bebas_shs)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            input.anggaran_id,
            input.master_sub_kegiatan_id,
            input.pagu.unwrap_or(0.0),
            input.sumber_dana_id,
            input.lokasi,
            input.waktu_pelaksanaan,
            input.keluaran,
            input.target_keluaran,
            input.bebas_shs.unwrap_or(false) as i64,
        ],
    ).map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn update_anggaran_sub_kegiatan(conn: &Connection, id: i64, pagu: f64, sumber_dana_id: Option<i64>, lokasi: Option<String>, waktu_pelaksanaan: Option<String>, keluaran: Option<String>, target_keluaran: Option<String>) -> Result<(), String> {
    conn.execute(
        "UPDATE anggaran_sub_kegiatan SET pagu=?1, sumber_dana_id=?2, lokasi=?3, waktu_pelaksanaan=?4, keluaran=?5, target_keluaran=?6 WHERE id=?7",
        params![pagu, sumber_dana_id, lokasi, waktu_pelaksanaan, keluaran, target_keluaran, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_anggaran_sub_kegiatan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute(
        "DELETE FROM anggaran_sub_kegiatan WHERE id = ?1",
        params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}
