use rusqlite::Connection;
use crate::models::anggaran::{
    Anggaran, TahapAnggaran, SuratEdaran, Penetapan,
    BuatSuratEdaranInput, TetapkanInput,
};

pub fn get_or_create(conn: &Connection, tahun_anggaran_id: i64) -> Result<Anggaran, String> {
    conn.execute(
        "INSERT OR IGNORE INTO anggaran (tahun_anggaran_id, tahap) VALUES (?1, 'bebas')",
        rusqlite::params![tahun_anggaran_id],
    ).map_err(|e| e.to_string())?;
    get_by_tahun(conn, tahun_anggaran_id)
}

pub fn get_by_tahun(conn: &Connection, tahun_anggaran_id: i64) -> Result<Anggaran, String> {
    conn.query_row(
        "SELECT id, tahun_anggaran_id, tahap, catatan, created_at
         FROM anggaran WHERE tahun_anggaran_id = ?1",
        rusqlite::params![tahun_anggaran_id],
        |row| {
            let tahap_str: String = row.get(2)?;
            Ok(Anggaran {
                id: row.get(0)?,
                tahun_anggaran_id: row.get(1)?,
                tahap: TahapAnggaran::from_str(&tahap_str).unwrap_or(TahapAnggaran::Bebas),
                catatan: row.get(3)?,
                created_at: row.get(4)?,
            })
        },
    ).map_err(|e| e.to_string())
}

pub fn get_by_id(conn: &Connection, id: i64) -> Result<Anggaran, String> {
    conn.query_row(
        "SELECT id, tahun_anggaran_id, tahap, catatan, created_at
         FROM anggaran WHERE id = ?1",
        rusqlite::params![id],
        |row| {
            let tahap_str: String = row.get(2)?;
            Ok(Anggaran {
                id: row.get(0)?,
                tahun_anggaran_id: row.get(1)?,
                tahap: TahapAnggaran::from_str(&tahap_str).unwrap_or(TahapAnggaran::Bebas),
                catatan: row.get(3)?,
                created_at: row.get(4)?,
            })
        },
    ).map_err(|e| e.to_string())
}

pub fn update_tahap(conn: &Connection, id: i64, tahap: &str) -> Result<(), String> {
    TahapAnggaran::from_str(tahap)
        .ok_or_else(|| format!("Tahap tidak valid: {}", tahap))?;
    conn.execute(
        "UPDATE anggaran SET tahap = ?1 WHERE id = ?2",
        rusqlite::params![tahap, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn update_catatan(conn: &Connection, id: i64, catatan: Option<String>) -> Result<(), String> {
    conn.execute(
        "UPDATE anggaran SET catatan = ?1 WHERE id = ?2",
        rusqlite::params![catatan, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_dashboard_summary(conn: &Connection, tahun_anggaran_id: i64) -> Result<(f64, f64, i64), String> {
    let anggaran = get_by_tahun(conn, tahun_anggaran_id)?;
    conn.query_row(
        // Total rincian dihitung per sub kegiatan di subquery agar pagu
        // tidak terjumlah berulang kali (satu kali per item).
        "SELECT
            COALESCE(SUM(ask.pagu), 0.0),
            COALESCE(SUM(COALESCE((
                SELECT SUM(
                    ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                    * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + ri.ppn/100.0)
                )
                FROM rincian_rekening rrek
                JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rrek.id
                JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
                JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
                WHERE rrek.anggaran_sub_kegiatan_id = ask.id
            ), 0.0)), 0.0),
            COUNT(ask.id)
         FROM anggaran_sub_kegiatan ask
         WHERE ask.anggaran_id = ?1",
        rusqlite::params![anggaran.id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).map_err(|e| e.to_string())
}

pub fn get_surat_edaran(conn: &Connection, anggaran_id: i64) -> Result<Vec<SuratEdaran>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, catatan, created_at
         FROM surat_edaran WHERE anggaran_id = ?1 ORDER BY created_at"
    ).map_err(|e| e.to_string())?;
    let result = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok(SuratEdaran {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            catatan: row.get(5)?,
            created_at: row.get(6)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok()).collect();
    Ok(result)
}

pub fn buat_surat_edaran(conn: &Connection, input: BuatSuratEdaranInput) -> Result<SuratEdaran, String> {
    conn.execute(
        "INSERT INTO surat_edaran (anggaran_id, jenis, nomor, tanggal, catatan)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![input.anggaran_id, input.jenis, input.nomor, input.tanggal, input.catatan],
    ).map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    conn.query_row(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, catatan, created_at
         FROM surat_edaran WHERE id = ?1",
        rusqlite::params![id],
        |row| Ok(SuratEdaran {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            catatan: row.get(5)?,
            created_at: row.get(6)?,
        }),
    ).map_err(|e| e.to_string())
}

pub fn hapus_surat_edaran(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM surat_edaran WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_penetapan(conn: &Connection, anggaran_id: i64) -> Result<Vec<Penetapan>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, created_at
         FROM penetapan WHERE anggaran_id = ?1 ORDER BY created_at"
    ).map_err(|e| e.to_string())?;
    let result = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok(Penetapan {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            surat_edaran_id: row.get(5)?,
            created_at: row.get(6)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok()).collect();
    Ok(result)
}

pub fn tetapkan(conn: &Connection, input: TetapkanInput) -> Result<Penetapan, String> {
    let data_json = ambil_snapshot(conn, input.anggaran_id)?;
    conn.execute(
        "INSERT INTO penetapan (anggaran_id, jenis, nomor, tanggal, surat_edaran_id, data_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            input.anggaran_id, input.jenis, input.nomor,
            input.tanggal, input.surat_edaran_id, data_json
        ],
    ).map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO jejak_rekam (anggaran_id, entitas, entitas_id, aksi, pesan)
         VALUES (?1, 'penetapan', ?2, 'tetapkan', ?3)",
        rusqlite::params![input.anggaran_id, id, format!("Ditetapkan sebagai {}", input.jenis)],
    ).map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, created_at
         FROM penetapan WHERE id = ?1",
        rusqlite::params![id],
        |row| Ok(Penetapan {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            surat_edaran_id: row.get(5)?,
            created_at: row.get(6)?,
        }),
    ).map_err(|e| e.to_string())
}

fn ambil_snapshot(conn: &Connection, anggaran_id: i64) -> Result<String, String> {
    let anggaran = get_by_id(conn, anggaran_id)?;
    let mut stmt = conn.prepare(
        "SELECT ask.id, ask.master_sub_kegiatan_id, msk.kode, msk.uraian, ask.pagu,
            COALESCE((
                SELECT SUM(ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                    * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + ri.ppn/100.0))
                FROM rincian_rekening rrek
                JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rrek.id
                JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
                JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
                WHERE rrek.anggaran_sub_kegiatan_id = ask.id
            ), 0.0)
         FROM anggaran_sub_kegiatan ask
         JOIN master_sub_kegiatan msk ON msk.id = ask.master_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY msk.kode"
    ).map_err(|e| e.to_string())?;
    let sub_kegiatan: Vec<serde_json::Value> = stmt.query_map(
        rusqlite::params![anggaran_id], |row| {
            Ok(serde_json::json!({
                "ask_id": row.get::<_,i64>(0)?,
                "master_sub_kegiatan_id": row.get::<_,i64>(1)?,
                "kode": row.get::<_,String>(2)?,
                "uraian": row.get::<_,String>(3)?,
                "pagu": row.get::<_,f64>(4)?,
                "total_rincian": row.get::<_,f64>(5)?,
            }))
        }
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok()).collect();
    Ok(serde_json::json!({
        "anggaran": {"id": anggaran.id, "tahun_anggaran_id": anggaran.tahun_anggaran_id, "tahap": anggaran.tahap.as_str()},
        "sub_kegiatan": sub_kegiatan,
    }).to_string())
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct SubKegiatanDiff {
    pub master_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub pagu_a: Option<f64>,
    pub pagu_b: Option<f64>,
    pub total_rincian_a: Option<f64>,
    pub total_rincian_b: Option<f64>,
    pub selisih_pagu: f64,
    pub selisih_rincian: f64,
    pub status: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct PerbandinganResult {
    pub penetapan_a: Penetapan,
    pub penetapan_b: Penetapan,
    pub sub_kegiatan: Vec<SubKegiatanDiff>,
    pub total_pagu_a: f64,
    pub total_pagu_b: f64,
    pub total_rincian_a: f64,
    pub total_rincian_b: f64,
}

pub fn bandingkan_penetapan(conn: &Connection, id_a: i64, id_b: i64) -> Result<PerbandinganResult, String> {
    let pen_a = get_penetapan_by_id(conn, id_a)?;
    let pen_b = get_penetapan_by_id(conn, id_b)?;
    let snap_a: serde_json::Value = serde_json::from_str(&get_penetapan_json(conn, id_a)?).map_err(|e| e.to_string())?;
    let snap_b: serde_json::Value = serde_json::from_str(&get_penetapan_json(conn, id_b)?).map_err(|e| e.to_string())?;
    use std::collections::HashMap;
    let parse_snap = |snap: &serde_json::Value| -> HashMap<i64, (String, String, f64, f64)> {
        snap["sub_kegiatan"].as_array().unwrap_or(&vec![]).iter().filter_map(|s| {
            Some((s["master_sub_kegiatan_id"].as_i64()?, (
                s["kode"].as_str()?.to_string(),
                s["uraian"].as_str()?.to_string(),
                s["pagu"].as_f64().unwrap_or(0.0),
                s["total_rincian"].as_f64().unwrap_or(0.0),
            )))
        }).collect()
    };
    let map_a = parse_snap(&snap_a);
    let map_b = parse_snap(&snap_b);
    let mut all_keys: Vec<i64> = map_a.keys().chain(map_b.keys()).cloned().collect();
    all_keys.sort(); all_keys.dedup();
    let mut diffs = Vec::new();
    let (mut tpa, mut tpb, mut tra, mut trb) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for msk_id in all_keys {
        let (kode, uraian) = map_a.get(&msk_id).or_else(|| map_b.get(&msk_id))
            .map(|(k,u,_,_)| (k.clone(), u.clone())).unwrap_or_default();
        let (pa, ta) = map_a.get(&msk_id).map(|v| (Some(v.2), Some(v.3))).unwrap_or((None,None));
        let (pb, tb) = map_b.get(&msk_id).map(|v| (Some(v.2), Some(v.3))).unwrap_or((None,None));
        tpa += pa.unwrap_or(0.0); tpb += pb.unwrap_or(0.0);
        tra += ta.unwrap_or(0.0); trb += tb.unwrap_or(0.0);
        let status = match (pa, pb) {
            (None, Some(_)) => "tambah", (Some(_), None) => "hapus",
            (Some(a), Some(b)) if (a-b).abs() < 0.01 => "sama", _ => "ubah",
        }.to_string();
        diffs.push(SubKegiatanDiff {
            master_sub_kegiatan_id: msk_id, kode, uraian,
            pagu_a: pa, pagu_b: pb, total_rincian_a: ta, total_rincian_b: tb,
            selisih_pagu: pb.unwrap_or(0.0) - pa.unwrap_or(0.0),
            selisih_rincian: tb.unwrap_or(0.0) - ta.unwrap_or(0.0),
            status,
        });
    }
    diffs.sort_by(|a,b| a.kode.cmp(&b.kode));
    Ok(PerbandinganResult { penetapan_a: pen_a, penetapan_b: pen_b, sub_kegiatan: diffs,
        total_pagu_a: tpa, total_pagu_b: tpb, total_rincian_a: tra, total_rincian_b: trb })
}

fn get_penetapan_by_id(conn: &Connection, id: i64) -> Result<Penetapan, String> {
    conn.query_row(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, created_at
         FROM penetapan WHERE id = ?1",
        rusqlite::params![id],
        |row| Ok(Penetapan {
            id: row.get(0)?, anggaran_id: row.get(1)?, jenis: row.get(2)?,
            nomor: row.get(3)?, tanggal: row.get(4)?, surat_edaran_id: row.get(5)?,
            created_at: row.get(6)?,
        }),
    ).map_err(|e| e.to_string())
}

fn get_penetapan_json(conn: &Connection, id: i64) -> Result<String, String> {
    conn.query_row("SELECT data_json FROM penetapan WHERE id = ?1",
        rusqlite::params![id], |row| row.get(0)).map_err(|e| e.to_string())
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
    fn dashboard_pagu_tidak_berlipat() {
        let conn = db_uji();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2027);
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian)
                VALUES (1, '1.1.1', 'S1'), (1, '1.1.2', 'S2');
             INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.02', 'Belanja', 3);",
        ).unwrap();
        let ang = get_or_create(&conn, 1).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu)
                VALUES ({0}, 1, 1000000), ({0}, 2, 500000);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (1, 'a');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'k');
             INSERT INTO rincian_item (rincian_keterangan_id, uraian, volume, satuan, harga, ppn)
                VALUES (1, 'i1', 1, 'u', 100, 0), (1, 'i2', 2, 'u', 100, 0), (1, 'i3', 1, 'u', 100, 11);",
            ang.id
        )).unwrap();

        let (pagu, rincian, jumlah) = get_dashboard_summary(&conn, 1).unwrap();
        assert_eq!(pagu, 1_500_000.0);
        assert!((rincian - 411.0).abs() < 1e-6, "rincian = {}", rincian);
        assert_eq!(jumlah, 2);
    }
}
