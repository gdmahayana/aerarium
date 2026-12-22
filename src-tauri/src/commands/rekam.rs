//! Rekam: titik simpan anggaran yang tidak bisa diubah.
//!
//! Setiap rekam menyimpan salinan penuh anggaran saat itu — sub kegiatan,
//! rekening, pengelompokan, keterangan, sampai item — sebagai JSON.
//! Penetapan (DPA/DPPA) adalah rekam berjenis `penetapan`.
//! Trigger `rekam_tidak_bisa_diubah` di DB menolak setiap UPDATE.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Rekam {
    pub id: i64,
    pub anggaran_id: i64,
    /// manual | otomatis | penetapan
    pub jenis: String,
    pub pesan: String,
    pub tahap: String,
    pub total_pagu: f64,
    pub total_rincian: f64,
    pub jumlah_sub_kegiatan: i64,
    pub jumlah_item: i64,
    pub created_at: String,
}

/// Versi format JSON snapshot. Naikkan jika strukturnya berubah.
pub const VERSI_SNAPSHOT: i64 = 2;

pub struct Snapshot {
    pub data: Value,
    pub total_pagu: f64,
    pub total_rincian: f64,
    pub jumlah_sub_kegiatan: i64,
    pub jumlah_item: i64,
}

fn total_item(volume: f64, k2: Option<f64>, k3: Option<f64>, k4: Option<f64>, harga: f64, ppn: f64) -> f64 {
    volume * k2.unwrap_or(1.0) * k3.unwrap_or(1.0) * k4.unwrap_or(1.0) * harga * (1.0 + ppn / 100.0)
}

/// Ambil salinan penuh anggaran. Format kompatibel dengan snapshot lama:
/// tiap elemen `sub_kegiatan` tetap punya `master_sub_kegiatan_id`, `kode`,
/// `uraian`, `pagu`, `total_rincian`, ditambah pohon `rekening`.
pub fn ambil_snapshot_penuh(conn: &Connection, anggaran_id: i64) -> Result<Snapshot, String> {
    let e = |e: rusqlite::Error| e.to_string();

    let (tahun_anggaran_id, tahap): (i64, String) = conn
        .query_row(
            "SELECT tahun_anggaran_id, tahap FROM anggaran WHERE id = ?1",
            params![anggaran_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(e)?;

    // --- Item, dikelompokkan per keterangan
    let mut item_per_ket: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut total_per_ket: HashMap<i64, f64> = HashMap::new();
    let mut jumlah_item = 0i64;
    {
        let mut stmt = conn
            .prepare(
                "SELECT ri.rincian_keterangan_id, ri.id, ri.shs_id, ri.uraian, ri.spesifikasi,
                        ri.volume, ri.satuan, ri.koef2, ri.satuan2, ri.koef3, ri.satuan3,
                        ri.koef4, ri.satuan4, ri.harga, ri.ppn, ri.realisasi
                 FROM rincian_item ri
                 JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
                 JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
                 JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
                 JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
                 WHERE ask.anggaran_id = ?1
                 ORDER BY ri.urutan, ri.id",
            )
            .map_err(e)?;
        let rows = stmt
            .query_map(params![anggaran_id], |r| {
                let volume: f64 = r.get(5)?;
                let k2: Option<f64> = r.get(7)?;
                let k3: Option<f64> = r.get(9)?;
                let k4: Option<f64> = r.get(11)?;
                let harga: f64 = r.get(13)?;
                let ppn: f64 = r.get(14)?;
                let total = total_item(volume, k2, k3, k4, harga, ppn);
                Ok((
                    r.get::<_, i64>(0)?,
                    total,
                    json!({
                        "item_id": r.get::<_, i64>(1)?,
                        "shs_id": r.get::<_, Option<i64>>(2)?,
                        "uraian": r.get::<_, String>(3)?,
                        "spesifikasi": r.get::<_, Option<String>>(4)?,
                        "volume": volume,
                        "satuan": r.get::<_, String>(6)?,
                        "koef2": k2, "satuan2": r.get::<_, Option<String>>(8)?,
                        "koef3": k3, "satuan3": r.get::<_, Option<String>>(10)?,
                        "koef4": k4, "satuan4": r.get::<_, Option<String>>(12)?,
                        "harga": harga,
                        "ppn": ppn,
                        "realisasi": r.get::<_, f64>(15)?,
                        "total": total,
                    }),
                ))
            })
            .map_err(e)?;
        for row in rows {
            let (ket_id, total, v) = row.map_err(e)?;
            *total_per_ket.entry(ket_id).or_insert(0.0) += total;
            item_per_ket.entry(ket_id).or_default().push(v);
            jumlah_item += 1;
        }
    }

    // --- Keterangan, per pengelompokan
    let mut ket_per_peng: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut total_per_peng: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT rk.rincian_pengelompokan_id, rk.id, rk.label
                 FROM rincian_keterangan rk
                 JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
                 JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
                 JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
                 WHERE ask.anggaran_id = ?1
                 ORDER BY rk.urutan, rk.id",
            )
            .map_err(e)?;
        let rows = stmt
            .query_map(params![anggaran_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
            })
            .map_err(e)?;
        for row in rows {
            let (peng_id, ket_id, label) = row.map_err(e)?;
            let total = total_per_ket.get(&ket_id).copied().unwrap_or(0.0);
            *total_per_peng.entry(peng_id).or_insert(0.0) += total;
            ket_per_peng.entry(peng_id).or_default().push(json!({
                "keterangan_id": ket_id,
                "label": label,
                "total": total,
                "item": item_per_ket.remove(&ket_id).unwrap_or_default(),
            }));
        }
    }

    // --- Pengelompokan, per rincian rekening
    let mut peng_per_rek: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut total_per_rek: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT rp.rincian_rekening_id, rp.id, rp.label, rp.jenis, rp.sumber_dana_id
                 FROM rincian_pengelompokan rp
                 JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
                 JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
                 WHERE ask.anggaran_id = ?1
                 ORDER BY rp.urutan, rp.id",
            )
            .map_err(e)?;
        let rows = stmt
            .query_map(params![anggaran_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })
            .map_err(e)?;
        for row in rows {
            let (rr_id, peng_id, label, jenis, sumber_dana_id) = row.map_err(e)?;
            let total = total_per_peng.get(&peng_id).copied().unwrap_or(0.0);
            *total_per_rek.entry(rr_id).or_insert(0.0) += total;
            peng_per_rek.entry(rr_id).or_default().push(json!({
                "pengelompokan_id": peng_id,
                "label": label,
                "jenis": jenis,
                "sumber_dana_id": sumber_dana_id,
                "total": total,
                "keterangan": ket_per_peng.remove(&peng_id).unwrap_or_default(),
            }));
        }
    }

    // --- Rincian rekening, per sub kegiatan
    let mut rek_per_ask: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut total_per_ask: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT rr.anggaran_sub_kegiatan_id, rr.id, rr.rekening_id, rek.kode, rek.uraian
                 FROM rincian_rekening rr
                 JOIN rekening rek ON rek.id = rr.rekening_id
                 JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
                 WHERE ask.anggaran_id = ?1
                 ORDER BY rek.kode, rr.urutan, rr.id",
            )
            .map_err(e)?;
        let rows = stmt
            .query_map(params![anggaran_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(e)?;
        for row in rows {
            let (ask_id, rr_id, rekening_id, kode, uraian) = row.map_err(e)?;
            let total = total_per_rek.get(&rr_id).copied().unwrap_or(0.0);
            *total_per_ask.entry(ask_id).or_insert(0.0) += total;
            rek_per_ask.entry(ask_id).or_default().push(json!({
                "rincian_rekening_id": rr_id,
                "rekening_id": rekening_id,
                "kode": kode,
                "uraian": uraian,
                "total": total,
                "pengelompokan": peng_per_rek.remove(&rr_id).unwrap_or_default(),
            }));
        }
    }

    // --- Sub kegiatan
    let mut sub_kegiatan = Vec::new();
    let (mut total_pagu, mut total_rincian) = (0.0f64, 0.0f64);
    {
        let mut stmt = conn
            .prepare(
                "SELECT ask.id, ask.master_sub_kegiatan_id, msk.kode, msk.uraian, ask.pagu,
                        ask.sumber_dana_id, ask.lokasi, ask.waktu_pelaksanaan,
                        ask.keluaran, ask.target_keluaran, ask.bebas_shs
                 FROM anggaran_sub_kegiatan ask
                 JOIN master_sub_kegiatan msk ON msk.id = ask.master_sub_kegiatan_id
                 WHERE ask.anggaran_id = ?1
                 ORDER BY msk.kode",
            )
            .map_err(e)?;
        let rows = stmt
            .query_map(params![anggaran_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, bool>(10)?,
                ))
            })
            .map_err(e)?;
        for row in rows {
            let (ask_id, msk_id, kode, uraian, pagu, sd, lokasi, waktu, keluaran, target, bebas) =
                row.map_err(e)?;
            let total = total_per_ask.get(&ask_id).copied().unwrap_or(0.0);
            total_pagu += pagu;
            total_rincian += total;
            sub_kegiatan.push(json!({
                "ask_id": ask_id,
                "master_sub_kegiatan_id": msk_id,
                "kode": kode,
                "uraian": uraian,
                "pagu": pagu,
                "total_rincian": total,
                "sumber_dana_id": sd,
                "lokasi": lokasi,
                "waktu_pelaksanaan": waktu,
                "keluaran": keluaran,
                "target_keluaran": target,
                "bebas_shs": bebas,
                "rekening": rek_per_ask.remove(&ask_id).unwrap_or_default(),
            }));
        }
    }

    let jumlah_sub_kegiatan = sub_kegiatan.len() as i64;
    Ok(Snapshot {
        data: json!({
            "versi": VERSI_SNAPSHOT,
            "anggaran": { "id": anggaran_id, "tahun_anggaran_id": tahun_anggaran_id, "tahap": tahap },
            "total_pagu": total_pagu,
            "total_rincian": total_rincian,
            "sub_kegiatan": sub_kegiatan,
        }),
        total_pagu,
        total_rincian,
        jumlah_sub_kegiatan,
        jumlah_item,
    })
}

fn baris_ke_rekam(r: &rusqlite::Row) -> rusqlite::Result<Rekam> {
    Ok(Rekam {
        id: r.get(0)?,
        anggaran_id: r.get(1)?,
        jenis: r.get(2)?,
        pesan: r.get(3)?,
        tahap: r.get(4)?,
        total_pagu: r.get(5)?,
        total_rincian: r.get(6)?,
        jumlah_sub_kegiatan: r.get(7)?,
        jumlah_item: r.get(8)?,
        created_at: r.get(9)?,
    })
}

const KOLOM_REKAM: &str = "id, anggaran_id, jenis, pesan, tahap, total_pagu, total_rincian,
     jumlah_sub_kegiatan, jumlah_item, created_at";

/// Simpan rekam baru dari kondisi anggaran saat ini.
pub fn simpan_rekam(conn: &Connection, anggaran_id: i64, jenis: &str, pesan: &str) -> Result<Rekam, String> {
    let pesan = pesan.trim();
    if pesan.is_empty() {
        return Err("Pesan rekam tidak boleh kosong".to_string());
    }
    let snap = ambil_snapshot_penuh(conn, anggaran_id)?;
    let tahap = snap.data["anggaran"]["tahap"].as_str().unwrap_or("").to_string();
    conn.execute(
        "INSERT INTO rekam (anggaran_id, jenis, pesan, tahap, total_pagu, total_rincian,
                            jumlah_sub_kegiatan, jumlah_item, data_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            anggaran_id, jenis, pesan, tahap, snap.total_pagu, snap.total_rincian,
            snap.jumlah_sub_kegiatan, snap.jumlah_item, snap.data.to_string()
        ],
    )
    .map_err(|e| e.to_string())?;
    get_rekam_by_id(conn, conn.last_insert_rowid())
}

/// Rekam otomatis: dilewati bila anggaran masih kosong.
pub fn rekam_otomatis(conn: &Connection, anggaran_id: i64, pesan: &str) -> Result<Option<Rekam>, String> {
    let ada: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM anggaran_sub_kegiatan WHERE anggaran_id = ?1",
            params![anggaran_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if ada == 0 {
        return Ok(None);
    }
    simpan_rekam(conn, anggaran_id, "otomatis", pesan).map(Some)
}

pub fn buat_rekam(conn: &Connection, anggaran_id: i64, pesan: &str) -> Result<Rekam, String> {
    simpan_rekam(conn, anggaran_id, "manual", pesan)
}

pub fn get_rekam_by_id(conn: &Connection, id: i64) -> Result<Rekam, String> {
    conn.query_row(
        &format!("SELECT {} FROM rekam WHERE id = ?1", KOLOM_REKAM),
        params![id],
        baris_ke_rekam,
    )
    .map_err(|e| e.to_string())
}

/// Daftar rekam, terbaru di atas. Tanpa data_json supaya ringan.
pub fn get_rekam(conn: &Connection, anggaran_id: i64) -> Result<Vec<Rekam>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM rekam WHERE anggaran_id = ?1 ORDER BY id DESC",
            KOLOM_REKAM
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![anggaran_id], baris_ke_rekam)
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Isi lengkap satu rekam (JSON snapshot), untuk dibandingkan/ditampilkan.
pub fn get_rekam_data(conn: &Connection, id: i64) -> Result<String, String> {
    conn.query_row("SELECT data_json FROM rekam WHERE id = ?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_berisi() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2027);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1);
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian)
                VALUES (1, '1.1.1', 'S1'), (1, '1.1.2', 'S2');
             INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.02.01.01.0024', 'Belanja ATK', 6);
             INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu)
                VALUES (1, 1, 1000000), (1, 2, 500000);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label) VALUES (1, 'Belanja ATK');
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'Kertas');
             INSERT INTO rincian_item (rincian_keterangan_id, uraian, volume, satuan, koef2, satuan2, harga, ppn)
                VALUES (1, 'Kertas A4', 10, 'rim', 2, 'bulan', 50000, 0),
                       (1, 'Map', 5, 'buah', NULL, NULL, 2000, 11);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn snapshot_penuh_sampai_item() {
        let conn = db_berisi();
        let s = ambil_snapshot_penuh(&conn, 1).unwrap();
        assert_eq!(s.jumlah_sub_kegiatan, 2);
        assert_eq!(s.jumlah_item, 2);
        assert_eq!(s.total_pagu, 1_500_000.0);
        // 10*2*50000 + 5*2000*1.11 = 1.000.000 + 11.100
        assert!((s.total_rincian - 1_011_100.0).abs() < 1e-6, "{}", s.total_rincian);
        let sub1 = &s.data["sub_kegiatan"][0];
        assert_eq!(sub1["kode"], "1.1.1");
        let item = &sub1["rekening"][0]["pengelompokan"][0]["keterangan"][0]["item"][0];
        assert_eq!(item["uraian"], "Kertas A4");
        assert_eq!(item["total"], 1_000_000.0);
        // Sub kegiatan kosong tetap tercatat
        assert_eq!(s.data["sub_kegiatan"][1]["rekening"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn rekam_tidak_bisa_diubah_dan_tetap_saat_data_berubah() {
        let conn = db_berisi();
        let r = buat_rekam(&conn, 1, "sebelum asistensi TAPD").unwrap();
        assert_eq!(r.jenis, "manual");
        assert_eq!(r.jumlah_item, 2);

        // Data kerja berubah → rekam lama tidak ikut berubah
        conn.execute("UPDATE rincian_item SET harga = 99999 WHERE id = 1", []).unwrap();
        let lama: Value = serde_json::from_str(&get_rekam_data(&conn, r.id).unwrap()).unwrap();
        assert_eq!(
            lama["sub_kegiatan"][0]["rekening"][0]["pengelompokan"][0]["keterangan"][0]["item"][0]["harga"],
            50000.0
        );

        // UPDATE langsung ke tabel rekam ditolak trigger
        let err = conn.execute("UPDATE rekam SET pesan = 'ubah' WHERE id = ?1", params![r.id]);
        assert!(err.is_err());
    }

    #[test]
    fn rekam_otomatis_dilewati_jika_kosong() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2028);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1);",
        )
        .unwrap();
        assert!(rekam_otomatis(&conn, 1, "ganti tahap").unwrap().is_none());
        assert!(buat_rekam(&conn, 1, "   ").is_err());
    }

    #[test]
    fn tetapkan_dan_ganti_tahap_membuat_rekam() {
        use crate::commands::anggaran::{bandingkan_penetapan, tetapkan, update_tahap};
        use crate::models::anggaran::TetapkanInput;
        let conn = db_berisi();

        update_tahap(&conn, 1, "rka").unwrap();
        update_tahap(&conn, 1, "rka").unwrap(); // tahap sama → tidak ada rekam baru
        let p1 = tetapkan(&conn, TetapkanInput {
            anggaran_id: 1, jenis: "DPA".into(), nomor: Some("900/12".into()),
            tanggal: None, surat_edaran_id: None,
        }).unwrap();
        conn.execute("UPDATE anggaran_sub_kegiatan SET pagu = 2000000 WHERE id = 1", []).unwrap();
        let p2 = tetapkan(&conn, TetapkanInput {
            anggaran_id: 1, jenis: "DPPA".into(), nomor: None,
            tanggal: None, surat_edaran_id: None,
        }).unwrap();

        let daftar = get_rekam(&conn, 1).unwrap();
        let jenis: Vec<&str> = daftar.iter().map(|r| r.jenis.as_str()).collect();
        assert_eq!(jenis, vec!["penetapan", "penetapan", "otomatis"]);
        assert_eq!(daftar[1].pesan, "Penetapan DPA nomor 900/12");
        assert_eq!(daftar[2].pesan, "Tahap diubah: bebas → rka");

        // Format snapshot baru tetap terbaca oleh perbandingan lama
        let hasil = bandingkan_penetapan(&conn, p1.id, p2.id).unwrap();
        assert_eq!(hasil.total_pagu_a, 1_500_000.0);
        assert_eq!(hasil.total_pagu_b, 2_500_000.0);
    }

    #[test]
    fn migrasi_11_menambah_rekam_id_di_db_lama() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE migrasi (id INTEGER PRIMARY KEY AUTOINCREMENT, versi INTEGER NOT NULL UNIQUE,
                                   deskripsi TEXT NOT NULL, diterapkan_at TEXT DEFAULT CURRENT_TIMESTAMP);
             INSERT INTO migrasi (versi, deskripsi) VALUES (10, 'lama');
             CREATE TABLE penetapan (id INTEGER PRIMARY KEY AUTOINCREMENT, anggaran_id INTEGER NOT NULL,
                 jenis TEXT NOT NULL CHECK(jenis IN ('DPA','DPPA')), nomor TEXT, tanggal TEXT,
                 surat_edaran_id INTEGER, data_json TEXT NOT NULL,
                 created_at TEXT DEFAULT CURRENT_TIMESTAMP);",
        ).unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        let kolom: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('penetapan') WHERE name = 'rekam_id'",
            [], |r| r.get(0)).unwrap();
        assert_eq!(kolom, 1);
        let versi: i64 = conn.query_row("SELECT MAX(versi) FROM migrasi", [], |r| r.get(0)).unwrap();
        assert_eq!(versi, 11);
        // Dijalankan ulang tetap aman
        crate::db::siapkan(&conn, None).unwrap();
    }
}

// ─── Ringkasan per sub kegiatan (untuk daftar sub kegiatan) ───────────

#[derive(Debug, Serialize)]
pub struct RingkasanSub {
    pub anggaran_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub total_rincian: f64,
    pub total_realisasi: f64,
    pub jumlah_item: i64,
    /// item yang belum memakai SHS resmi (null atau masih SHS rencana)
    pub item_belum_resmi: i64,
}

pub fn get_ringkasan_sub_kegiatan(conn: &Connection, anggaran_id: i64) -> Result<Vec<RingkasanSub>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT ask.id, msk.kode, msk.uraian,
                    COALESCE(SUM(ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                        * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + ri.ppn/100.0)), 0.0),
                    COALESCE(SUM(ri.realisasi), 0.0),
                    COUNT(ri.id),
                    COALESCE(SUM(CASE WHEN ri.id IS NOT NULL
                        AND (s.id IS NULL OR s.sumber <> 'resmi') THEN 1 ELSE 0 END), 0)
             FROM anggaran_sub_kegiatan ask
             JOIN master_sub_kegiatan msk ON msk.id = ask.master_sub_kegiatan_id
             LEFT JOIN rincian_rekening rr ON rr.anggaran_sub_kegiatan_id = ask.id
             LEFT JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rr.id
             LEFT JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
             LEFT JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
             LEFT JOIN shs s ON s.id = ri.shs_id
             WHERE ask.anggaran_id = ?1
             GROUP BY ask.id
             ORDER BY msk.kode",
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
        // Sub kegiatan dengan master nonaktif tetap punya nama, dan kosong = 0
        assert_eq!(r[1].uraian, "S2 nonaktif");
        assert_eq!((r[1].total_rincian, r[1].jumlah_item, r[1].item_belum_resmi), (0.0, 0, 0));
    }
}
