use rusqlite::Connection;
use crate::commands::nama_tahun;
use crate::commands::rekening::{uraian_tampil, Kamus};
use crate::commands::tautan_shs::{kode_shs, REKENING_GAJI};
use crate::models::rincian::{
    SumberDana, TambahSumberDanaInput,
    RincianRekening, TambahRincianRekeningInput,
    RincianPengelompokan, TambahRincianPengelompokanInput,
    RincianKeterangan, TambahRincianKeteranganInput,
    RincianItem, TambahRincianItemInput,
    KeteranganUtuh, PengelompokanUtuh, RekeningUtuh, RincianSub,
};

// === SUMBER DANA ===

pub fn get_sumber_dana(conn: &Connection, tahun_anggaran_id: i64) -> Result<Vec<SumberDana>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, tahun_anggaran_id, kode, nama, created_at,
                    id IN (SELECT sumber_dana_id FROM rincian_pengelompokan WHERE sumber_dana_id IS NOT NULL
                           UNION SELECT sumber_dana_id FROM anggaran_sub_kegiatan WHERE sumber_dana_id IS NOT NULL)
             FROM sumber_dana WHERE tahun_anggaran_id = ?1 ORDER BY kode",
        )
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![tahun_anggaran_id], |row| {
            Ok(SumberDana {
                id: row.get(0)?,
                tahun_anggaran_id: row.get(1)?,
                kode: row.get(2)?,
                nama: row.get(3)?,
                created_at: row.get(4)?,
                dipakai: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

pub fn tambah_sumber_dana(conn: &Connection, input: TambahSumberDanaInput) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (?1, ?2, ?3)",
        rusqlite::params![input.tahun_anggaran_id, input.kode, input.nama],
    ).map_err(|e| format!("Gagal tambah sumber dana: {}", e))?;
    Ok(conn.last_insert_rowid())
}

// === RINCIAN SATU SUB KEGIATAN ===

/// Seluruh rincian satu sub kegiatan, supaya halaman tidak memintanya satu per satu.
pub fn get_rincian_sub(conn: &Connection, anggaran_sub_kegiatan_id: i64) -> Result<RincianSub, String> {
    let mut rekening = Vec::new();
    for rek in get_rincian_rekening(conn, anggaran_sub_kegiatan_id)? {
        let mut pengelompokan = Vec::new();
        for pg in get_rincian_pengelompokan(conn, rek.id)? {
            let mut keterangan = Vec::new();
            for ket in get_rincian_keterangan(conn, pg.id)? {
                keterangan.push(KeteranganUtuh { item: get_rincian_item(conn, ket.id)?, keterangan: ket });
            }
            pengelompokan.push(PengelompokanUtuh { pengelompokan: pg, keterangan });
        }
        rekening.push(RekeningUtuh { rekening: rek, pengelompokan });
    }
    let ids = rekening
        .iter()
        .flat_map(|r| &r.pengelompokan)
        .flat_map(|p| &p.keterangan)
        .flat_map(|k| &k.item)
        .filter_map(|i| i.shs_id)
        .collect();
    Ok(RincianSub { rekening, kode_shs: kode_shs(conn, &ids).map_err(|e| e.to_string())? })
}

// === RINCIAN REKENING ===

pub fn get_rincian_rekening(conn: &Connection, anggaran_sub_kegiatan_id: i64) -> Result<Vec<RincianRekening>, String> {
    let tahun = nama_tahun::dari_sub(conn, anggaran_sub_kegiatan_id).map_err(|e| e.to_string())?;
    let nama = nama_tahun::uraian("rekening", "r", "?2");
    let mut stmt = conn
        .prepare(&format!("
            SELECT rr.id, rr.anggaran_sub_kegiatan_id, rr.rekening_id,
                   r.kode, {nama}, rr.urutan, rr.created_at, COALESCE({REKENING_GAJI}, 0)
            FROM rincian_rekening rr
            LEFT JOIN rekening r ON r.id = rr.rekening_id
            WHERE rr.anggaran_sub_kegiatan_id = ?1
            ORDER BY rr.urutan
        "))
        .map_err(|e| e.to_string())?;
    let kamus = Kamus::muat(conn, tahun).map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![anggaran_sub_kegiatan_id, tahun], |row| {
            let kode: Option<String> = row.get(3)?;
            let uraian: Option<String> = row.get(4)?;
            Ok(RincianRekening {
                jenjang: kode.as_deref().map(|k| kamus.jenjang(k)).unwrap_or_default(),
                id: row.get(0)?,
                anggaran_sub_kegiatan_id: row.get(1)?,
                rekening_id: row.get(2)?,
                rekening_uraian: uraian.map(|u| uraian_tampil(kode.as_deref().unwrap_or(""), u)),
                rekening_kode: kode,
                urutan: row.get(5)?,
                created_at: row.get(6)?,
                gaji: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

pub fn tambah_rincian_rekening(conn: &Connection, input: TambahRincianRekeningInput) -> Result<i64, String> {
    let urutan = input.urutan.unwrap_or(0);
    conn.execute(
        "INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id, urutan) VALUES (?1, ?2, ?3)",
        rusqlite::params![input.anggaran_sub_kegiatan_id, input.rekening_id, urutan],
    ).map_err(|e| format!("Gagal tambah rincian rekening: {}", e))?;
    Ok(conn.last_insert_rowid())
}

// === RINCIAN PENGELOMPOKAN ===

pub fn get_rincian_pengelompokan(conn: &Connection, rincian_rekening_id: i64) -> Result<Vec<RincianPengelompokan>, String> {
    let mut stmt = conn
        .prepare("
            SELECT rp.id, rp.rincian_rekening_id, rp.label, rp.jenis,
                   rp.sumber_dana_id, sd.nama, rp.urutan, rp.created_at
            FROM rincian_pengelompokan rp
            LEFT JOIN sumber_dana sd ON sd.id = rp.sumber_dana_id
            WHERE rp.rincian_rekening_id = ?1
            ORDER BY rp.urutan
        ")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![rincian_rekening_id], |row| {
            Ok(RincianPengelompokan {
                id: row.get(0)?,
                rincian_rekening_id: row.get(1)?,
                label: row.get(2)?,
                jenis: row.get(3)?,
                sumber_dana_id: row.get(4)?,
                sumber_dana_nama: row.get(5)?,
                urutan: row.get(6)?,
                created_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

pub fn tambah_rincian_pengelompokan(conn: &Connection, input: TambahRincianPengelompokanInput) -> Result<i64, String> {
    let jenis = input.jenis.unwrap_or_else(|| "pengelompokan".to_string());
    let urutan = input.urutan.unwrap_or(0);
    conn.execute(
        "INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, jenis, sumber_dana_id, urutan) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![input.rincian_rekening_id, input.label, jenis, input.sumber_dana_id, urutan],
    ).map_err(|e| format!("Gagal tambah pengelompokan: {}", e))?;
    Ok(conn.last_insert_rowid())
}

/// Ubah nama, jenis, dan sumber dana. Id-nya tetap, jadi keterangan dan itemnya tidak tersentuh.
pub fn ubah_rincian_pengelompokan(
    conn: &Connection, id: i64, label: &str, jenis: &str, sumber_dana_id: Option<i64>,
) -> Result<(), String> {
    let label = label.trim();
    if label.is_empty() {
        return Err("Nama pengelompokan belum diisi".into());
    }
    let n = conn
        .execute(
            "UPDATE rincian_pengelompokan SET label = ?2, jenis = ?3, sumber_dana_id = ?4 WHERE id = ?1",
            rusqlite::params![id, label, jenis, sumber_dana_id],
        )
        .map_err(|e| format!("Gagal mengubah pengelompokan: {e}"))?;
    if n == 0 { Err("Pengelompokan tidak ditemukan".into()) } else { Ok(()) }
}

// === RINCIAN KETERANGAN ===

pub fn get_rincian_keterangan(conn: &Connection, rincian_pengelompokan_id: i64) -> Result<Vec<RincianKeterangan>, String> {
    let mut stmt = conn
        .prepare("SELECT id, rincian_pengelompokan_id, label, urutan, created_at FROM rincian_keterangan WHERE rincian_pengelompokan_id = ?1 ORDER BY urutan")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![rincian_pengelompokan_id], |row| {
            Ok(RincianKeterangan {
                id: row.get(0)?,
                rincian_pengelompokan_id: row.get(1)?,
                label: row.get(2)?,
                urutan: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

pub fn tambah_rincian_keterangan(conn: &Connection, input: TambahRincianKeteranganInput) -> Result<i64, String> {
    let urutan = input.urutan.unwrap_or(0);
    conn.execute(
        "INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label, urutan) VALUES (?1, ?2, ?3)",
        rusqlite::params![input.rincian_pengelompokan_id, input.label, urutan],
    ).map_err(|e| format!("Gagal tambah keterangan: {}", e))?;
    Ok(conn.last_insert_rowid())
}

// === RINCIAN ITEM ===

pub fn get_rincian_item(conn: &Connection, rincian_keterangan_id: i64) -> Result<Vec<RincianItem>, String> {
    let mut stmt = conn
        .prepare("SELECT ri.id, ri.rincian_keterangan_id, ri.shs_id, ri.uraian, ri.spesifikasi, ri.volume, ri.satuan, ri.koef2, ri.satuan2, ri.koef3, ri.satuan3, ri.koef4, ri.satuan4, ri.harga, ri.ppn, ri.realisasi, ri.dikunci, ri.urutan, ri.created_at, s.kode, s.uraian, s.satuan, s.harga, s.sumber FROM rincian_item ri LEFT JOIN shs s ON s.id = ri.shs_id WHERE ri.rincian_keterangan_id = ?1 ORDER BY ri.urutan")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![rincian_keterangan_id], |row| {
            let dikunci: i32 = row.get(16)?;
            Ok(RincianItem {
                id: row.get(0)?,
                rincian_keterangan_id: row.get(1)?,
                shs_id: row.get(2)?,
                uraian: row.get(3)?,
                spesifikasi: row.get(4)?,
                volume: row.get(5)?,
                satuan: row.get(6)?,
                koef2: row.get(7)?,
                satuan2: row.get(8)?,
                koef3: row.get(9)?,
                satuan3: row.get(10)?,
                koef4: row.get(11)?,
                satuan4: row.get(12)?,
                harga: row.get(13)?,
                ppn: row.get(14)?,
                realisasi: row.get(15)?,
                dikunci: dikunci != 0,
                urutan: row.get(17)?,
                created_at: row.get(18)?,
                shs_kode: row.get(19)?,
                shs_uraian: row.get(20)?,
                shs_satuan: row.get(21)?,
                shs_harga: row.get(22)?,
                shs_sumber: row.get(23)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

pub fn tambah_rincian_item(conn: &Connection, input: TambahRincianItemInput) -> Result<i64, String> {
    let ppn = input.ppn.unwrap_or(0.0);
    let urutan = input.urutan.unwrap_or(0);
    conn.execute(
        "INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan, koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, urutan) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        rusqlite::params![
            input.rincian_keterangan_id,
            input.shs_id,
            input.uraian,
            input.spesifikasi,
            input.volume,
            input.satuan,
            input.koef2,
            input.satuan2,
            input.koef3,
            input.satuan3,
            input.koef4,
            input.satuan4,
            input.harga,
            ppn,
            urutan,
                    ],
    ).map_err(|e| format!("Gagal tambah item: {}", e))?;
    let id = conn.last_insert_rowid();
    crate::commands::ancer_ancer::ikutkan_item_baru(conn, id)?;
    Ok(id)
}

pub fn update_realisasi(conn: &Connection, id: i64, realisasi: f64) -> Result<(), String> {
    let anggaran_id: i64 = conn.query_row(
        "SELECT ask.anggaran_id FROM rincian_item ri
         JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
         JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
         JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         WHERE ri.id = ?1",
        rusqlite::params![id],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    crate::commands::ruang_kerja::wajib_di_utama(conn, anggaran_id, "Realisasi dicatat")?;
    conn.execute("UPDATE rincian_item SET realisasi = ?1 WHERE id = ?2", rusqlite::params![realisasi, id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_rincian_item(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM rincian_item WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_rincian_rekening(conn: &Connection, id: i64) -> Result<(), String> {
    // Hapus cascade manual: item → keterangan → pengelompokan → rekening
    conn.execute_batch(&format!(
        "DELETE FROM rincian_item WHERE rincian_keterangan_id IN (
            SELECT rk.id FROM rincian_keterangan rk
            JOIN rincian_pengelompokan rp ON rk.rincian_pengelompokan_id = rp.id
            WHERE rp.rincian_rekening_id = {id}
         );
         DELETE FROM rincian_keterangan WHERE rincian_pengelompokan_id IN (
            SELECT id FROM rincian_pengelompokan WHERE rincian_rekening_id = {id}
         );
         DELETE FROM rincian_pengelompokan WHERE rincian_rekening_id = {id};
         DELETE FROM rincian_rekening WHERE id = {id};",
        id = id
    )).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_rincian_pengelompokan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute_batch(&format!(
        "DELETE FROM rincian_item WHERE rincian_keterangan_id IN (
            SELECT id FROM rincian_keterangan WHERE rincian_pengelompokan_id = {id}
         );
         DELETE FROM rincian_keterangan WHERE rincian_pengelompokan_id = {id};
         DELETE FROM rincian_pengelompokan WHERE id = {id};",
        id = id
    )).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn hapus_rincian_keterangan(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute_batch(&format!(
        "DELETE FROM rincian_item WHERE rincian_keterangan_id = {id};
         DELETE FROM rincian_keterangan WHERE id = {id};",
        id = id
    )).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn update_rincian_item(
    conn: &Connection,
    id: i64,
    shs_id: Option<i64>,
    uraian: &str,
    spesifikasi: Option<&str>,
    volume: f64,
    satuan: &str,
    koef2: Option<f64>,
    satuan2: Option<&str>,
    koef3: Option<f64>,
    satuan3: Option<&str>,
    koef4: Option<f64>,
    satuan4: Option<&str>,
    harga: f64,
    ppn: f64,
) -> Result<(), String> {
    conn.execute(
        "UPDATE rincian_item SET uraian=?1, spesifikasi=?2, volume=?3, satuan=?4, koef2=?5, satuan2=?6, koef3=?7, satuan3=?8, koef4=?9, satuan4=?10, harga=?11, ppn=?12, shs_id=?14 WHERE id=?13",
        rusqlite::params![uraian, spesifikasi, volume, satuan, koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, id, shs_id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn cek_status_rincian(conn: &Connection, anggaran_id: i64) -> Result<Vec<(i64, bool)>, String> {
    let mut stmt = conn.prepare(&format!("
        SELECT dsk.id,
               COUNT(CASE WHEN {REKENING_GAJI} THEN NULL
                          WHEN ri.shs_id IS NULL THEN 1
                          WHEN s.sumber != 'resmi' THEN 1
                          ELSE NULL END) as belum_resmi
        FROM anggaran_sub_kegiatan dsk
        LEFT JOIN rincian_rekening rrek ON rrek.anggaran_sub_kegiatan_id = dsk.id
        LEFT JOIN rekening r ON r.id = rrek.rekening_id
        LEFT JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rrek.id
        LEFT JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
        LEFT JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
        LEFT JOIN shs s ON s.id = ri.shs_id
        WHERE dsk.anggaran_id = ?1 AND dsk.bebas_shs = 0
        GROUP BY dsk.id
    ")).map_err(|e| e.to_string())?;

    let rows = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)? > 0))
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(rows)
}

pub fn get_shs_rencana_dipakai(conn: &Connection, anggaran_id: i64) -> Result<Vec<(i64, String, String, String, f64)>, String> {
    // Return: (shs_id, jenis, kode, uraian, harga)
    let mut stmt = conn.prepare("
        SELECT DISTINCT s.id, s.jenis, s.kode, s.uraian, s.harga
        FROM rincian_item ri
        JOIN shs s ON s.id = ri.shs_id
        JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
        JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
        JOIN rincian_rekening rrek ON rrek.id = rp.rincian_rekening_id
        JOIN anggaran_sub_kegiatan dsk ON dsk.id = rrek.anggaran_sub_kegiatan_id
        WHERE dsk.anggaran_id = ?1 AND s.sumber = 'rencana'
        ORDER BY s.jenis, s.kode
    ").map_err(|e| e.to_string())?;

    let rows = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(rows)
}

pub fn terapkan_pemetaan_shs(
    conn: &Connection,
    anggaran_id: i64,
    pemetaan: Vec<(i64, i64)>, // (shs_rencana_id, shs_resmi_id)
) -> Result<usize, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let conn: &Connection = &tx;
    let mut total_updated = 0;

    for (rencana_id, resmi_id) in &pemetaan {
        // Ambil harga SHS resmi
        let harga_resmi: f64 = conn.query_row(
            "SELECT harga FROM shs WHERE id = ?1 AND sumber = 'resmi'",
            rusqlite::params![resmi_id],
            |row| row.get(0),
        ).map_err(|e| format!("SHS resmi id={} tidak ditemukan: {}", resmi_id, e))?;

        // Update semua rincian_item di dokumen ini yang pakai shs_rencana_id
        let n = conn.execute("
            UPDATE rincian_item SET shs_id = ?1, harga = ?2
            WHERE shs_id = ?3
              AND rincian_keterangan_id IN (
                SELECT rk.id FROM rincian_keterangan rk
                JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
                JOIN rincian_rekening rrek ON rrek.id = rp.rincian_rekening_id
                JOIN anggaran_sub_kegiatan dsk ON dsk.id = rrek.anggaran_sub_kegiatan_id
                WHERE dsk.anggaran_id = ?4
              )
        ", rusqlite::params![resmi_id, harga_resmi, rencana_id, anggaran_id])
        .map_err(|e| e.to_string())?;

        total_updated += n;
        super::usulan_shs::pasangkan(conn, *rencana_id, *resmi_id).map_err(|e| e.to_string())?;
    }
    let tahun = conn
        .query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    super::usulan_shs::sinkron(conn, tahun).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(total_updated)
}

