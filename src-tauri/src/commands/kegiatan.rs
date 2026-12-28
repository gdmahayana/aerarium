use rusqlite::{Connection, Result, params};
use crate::commands::nama_tahun::{self, isian_sub, uraian, TAHUN_ANGGARAN};
use crate::commands::tautan_shs::REKENING_GAJI;
use crate::models::kegiatan::{
    MasterProgram, TambahMasterProgramInput,
    MasterKegiatan, TambahMasterKegiatanInput,
    MasterSubKegiatan, TambahMasterSubKegiatanInput,
    AnggaranSubKegiatan, TambahAnggaranSubKegiatanInput,
};

// =====================
// Master Program
// =====================

pub fn get_master_program(conn: &Connection, tahun: i64) -> Result<Vec<MasterProgram>, String> {
    let mut stmt = conn.prepare(
        &format!("SELECT m.id, m.kode, {}, m.aktif, m.created_at FROM master_program m ORDER BY m.kode", uraian("master_program", "m", "?1"))
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([tahun], |row| {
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

pub fn get_master_kegiatan(conn: &Connection, tahun: i64, master_program_id: i64) -> Result<Vec<MasterKegiatan>, String> {
    let mut stmt = conn.prepare(
        &format!("SELECT m.id, m.master_program_id, m.kode, {}, m.aktif, m.created_at FROM master_kegiatan m WHERE m.master_program_id = ?2 ORDER BY m.kode", uraian("master_kegiatan", "m", "?1"))
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![tahun, master_program_id], |row| {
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

/// Sub kegiatan dengan nama dan kinerja menurut tahun `?1`
fn pilih_sub() -> String {
    let isian = |kolom| isian_sub("m", kolom, "?1");
    format!(
        "SELECT m.id, m.master_kegiatan_id, m.kode, {}, m.aktif, m.created_at, {}, {}, {} FROM master_sub_kegiatan m",
        uraian("master_sub_kegiatan", "m", "?1"), isian("kinerja"), isian("indikator"), isian("satuan"),
    )
}

pub fn get_master_sub_kegiatan(conn: &Connection, tahun: i64, master_kegiatan_id: i64) -> Result<Vec<MasterSubKegiatan>, String> {
    let mut stmt = conn.prepare(
        &format!("{} WHERE m.master_kegiatan_id = ?2 ORDER BY m.kode", pilih_sub())
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map(params![tahun, master_kegiatan_id], |row| {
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

pub fn get_master_sub_kegiatan_aktif(conn: &Connection, tahun: i64) -> Result<Vec<MasterSubKegiatan>, String> {
    let mut stmt = conn.prepare(
        &format!("{} WHERE m.aktif = 1 ORDER BY m.kode", pilih_sub())
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([tahun], |row| {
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

pub fn update_kinerja_sub_kegiatan(conn: &Connection, tahun: i64, id: i64, kinerja: &str, indikator: &str, satuan: &str) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for (kolom, nilai) in [("kinerja", kinerja), ("indikator", indikator), ("satuan", satuan)] {
        nama_tahun::ubah(&tx, "master_sub_kegiatan", id, tahun, kolom, nilai).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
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
    crate::commands::ruang_kerja::hapus_sub_kegiatan(conn, id)
}

// ─── Ringkasan per sub kegiatan (untuk daftar sub kegiatan) ───────────

#[derive(Debug, serde::Serialize)]
pub struct RingkasanSub {
    pub anggaran_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub total_rincian: f64,
    pub total_realisasi: f64,
    pub jumlah_item: i64,
    /// item yang belum memakai SHS resmi (null atau masih SHS rencana), tanpa gaji
    pub item_belum_resmi: i64,
}

pub fn get_ringkasan_sub_kegiatan(conn: &Connection, anggaran_id: i64) -> Result<Vec<RingkasanSub>, String> {
    let mut stmt = conn
        .prepare(
            &format!("SELECT ask.id, msk.kode, {},
                    COALESCE(SUM(ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                        * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + ri.ppn/100.0)), 0.0),
                    COALESCE(SUM(ri.realisasi), 0.0),
                    COUNT(ri.id),
                    COALESCE(SUM(CASE WHEN ri.id IS NOT NULL
                        AND NOT COALESCE({REKENING_GAJI}, 0)
                        AND (s.id IS NULL OR s.sumber <> 'resmi') THEN 1 ELSE 0 END), 0)
             FROM anggaran_sub_kegiatan ask
             JOIN master_sub_kegiatan msk ON msk.id = ask.master_sub_kegiatan_id
             LEFT JOIN rincian_rekening rr ON rr.anggaran_sub_kegiatan_id = ask.id
             LEFT JOIN rekening r ON r.id = rr.rekening_id
             LEFT JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rr.id
             LEFT JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
             LEFT JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
             LEFT JOIN shs s ON s.id = ri.shs_id
             WHERE ask.anggaran_id = ?1
             GROUP BY ask.id
             ORDER BY msk.kode", uraian("master_sub_kegiatan", "msk", TAHUN_ANGGARAN)),
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![anggaran_id], |r| {
            Ok(RingkasanSub {
                anggaran_sub_kegiatan_id: r.get(0)?,
                kode: r.get(1)?,
                uraian: r.get(2)?,
                total_rincian: r.get(3)?,
                total_realisasi: r.get(4)?,
                jumlah_item: r.get(5)?,
                item_belum_resmi: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests_ringkasan {
    use super::*;

    #[test]
    fn ringkasan_per_sub_termasuk_yang_kosong() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2027);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1);
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian, aktif)
                VALUES (1, '1.1.1', 'S1', 1), (1, '1.1.2', 'S2 nonaktif', 0);
             INSERT INTO rekening (kode, uraian, level) VALUES ('5', 'Belanja', 1);
             INSERT INTO shs (tahun_anggaran_id, sumber, kode, uraian, satuan, harga) VALUES (1, 'resmi', 'A', 'A', 'u', 100);
             INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1000), (1, 2, 500);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (1, 'a');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'k');
             INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, volume, satuan, harga, ppn, realisasi)
                VALUES (1, 1, 'resmi', 2, 'u', 100, 0, 50), (1, NULL, 'manual', 1, 'u', 300, 0, 0);",
        )
        .unwrap();
        let r = get_ringkasan_sub_kegiatan(&conn, 1).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].total_rincian, r[0].jumlah_item, r[0].item_belum_resmi, r[0].total_realisasi), (500.0, 2, 1, 50.0));
        // Gaji tidak memakai SHS, jadi tidak dihitung
        conn.execute("UPDATE rekening SET kode = '5.1.01.01.001.00001' WHERE id = 1", []).unwrap();
        assert_eq!(get_ringkasan_sub_kegiatan(&conn, 1).unwrap()[0].item_belum_resmi, 0);
        // Sub kegiatan dengan master nonaktif tetap punya nama, dan kosong = 0
        assert_eq!(r[1].uraian, "S2 nonaktif");
        assert_eq!((r[1].total_rincian, r[1].jumlah_item, r[1].item_belum_resmi), (0.0, 0, 0));
    }
}
