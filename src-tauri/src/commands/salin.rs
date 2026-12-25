//! Salin rincian dari tahun lain (atau rekam/penetapan mana pun) ke anggaran aktif.
//!
//! Sumbernya snapshot (lihat `bandingkan::Sumber`), jadi bisa dari DPA tahun lalu,
//! rekam tertentu, atau kondisi kerja tahun lain. Data yang terikat tahun
//! dipetakan ulang ke tahun tujuan:
//! - SHS: dicocokkan lewat id_sipd, lalu kode; diutamakan SHS resmi
//! - Sumber dana: dicocokkan lewat kode
//! Realisasi selalu kembali ke 0.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::commands::bandingkan::{muat_snapshot, Sumber};
use crate::commands::impor_rincian::cari_sumber_dana;
use crate::commands::ruang_kerja;

#[derive(Debug, Serialize)]
pub struct SubPratinjau {
    pub master_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub pagu: f64,
    pub total_rincian: f64,
    pub jumlah_item: i64,
    /// Sub kegiatan ini sudah ada di anggaran tujuan
    pub sudah_ada: bool,
    /// ...dan sudah berisi rincian (akan dilewati saat salin)
    pub sudah_berisi: bool,
}

#[derive(Debug, Serialize)]
pub struct Pratinjau {
    pub label: String,
    /// false = penetapan format lama, tidak bisa disalin sampai item
    pub penuh: bool,
    pub sub_kegiatan: Vec<SubPratinjau>,
}

#[derive(Debug, Deserialize)]
pub struct OpsiSalin {
    pub sumber: Sumber,
    pub anggaran_tujuan_id: i64,
    pub master_sub_kegiatan_ids: Vec<i64>,
    /// Salin pagu sub kegiatan dari sumber (untuk sub kegiatan baru)
    pub salin_pagu: bool,
    /// Ganti harga item dengan harga SHS tahun tujuan bila SHS-nya cocok
    pub sesuaikan_harga: bool,
}

#[derive(Debug, Serialize, Default)]
pub struct HasilSalin {
    pub sub_disalin: i64,
    pub sub_dilewati: Vec<String>,
    pub item_disalin: i64,
    pub item_harga_berubah: i64,
    pub item_tanpa_shs: i64,
    pub rekam_id: Option<i64>,
}

fn jumlah_item(sub: &Value) -> i64 {
    let mut n = 0;
    for rek in sub["rekening"].as_array().into_iter().flatten() {
        for peng in rek["pengelompokan"].as_array().into_iter().flatten() {
            for ket in peng["keterangan"].as_array().into_iter().flatten() {
                n += ket["item"].as_array().map(|a| a.len() as i64).unwrap_or(0);
            }
        }
    }
    n
}

fn status_tujuan(conn: &Connection, anggaran_id: i64, msk_id: i64) -> Result<(Option<i64>, bool), String> {
    let ask_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM anggaran_sub_kegiatan WHERE anggaran_id = ?1 AND master_sub_kegiatan_id = ?2",
            params![anggaran_id, msk_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let berisi = match ask_id {
        Some(id) => conn
            .query_row(
                "SELECT COUNT(*) FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1",
                params![id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())?
            > 0,
        None => false,
    };
    Ok((ask_id, berisi))
}

pub fn pratinjau(conn: &Connection, sumber: Sumber, anggaran_tujuan_id: i64) -> Result<Pratinjau, String> {
    let (label, data, penuh) = muat_snapshot(conn, &sumber)?;
    let mut sub_kegiatan = Vec::new();
    for s in data["sub_kegiatan"].as_array().into_iter().flatten() {
        let msk_id = s["master_sub_kegiatan_id"].as_i64().unwrap_or(0);
        let (ask, berisi) = status_tujuan(conn, anggaran_tujuan_id, msk_id)?;
        sub_kegiatan.push(SubPratinjau {
            master_sub_kegiatan_id: msk_id,
            kode: s["kode"].as_str().unwrap_or("").into(),
            uraian: s["uraian"].as_str().unwrap_or("").into(),
            pagu: s["pagu"].as_f64().unwrap_or(0.0),
            total_rincian: s["total_rincian"].as_f64().unwrap_or(0.0),
            jumlah_item: jumlah_item(s),
            sudah_ada: ask.is_some(),
            sudah_berisi: berisi,
        });
    }
    Ok(Pratinjau { label, penuh, sub_kegiatan })
}

/// Cari padanan SHS di tahun tujuan: id_sipd dulu, lalu kode. Resmi diutamakan.
fn petakan_shs(conn: &Connection, shs_id: i64, tahun_tujuan: i64) -> Result<Option<(i64, f64)>, String> {
    let asal: Option<(Option<String>, String, i64)> = conn
        .query_row(
            "SELECT id_sipd, kode, tahun_anggaran_id FROM shs WHERE id = ?1",
            params![shs_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((id_sipd, kode, tahun_asal)) = asal else { return Ok(None) };
    if tahun_asal == tahun_tujuan {
        let harga: f64 = conn
            .query_row("SELECT harga FROM shs WHERE id = ?1", params![shs_id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        return Ok(Some((shs_id, harga)));
    }
    let cari = |kolom: &str, nilai: &str| -> Result<Option<(i64, f64)>, String> {
        conn.query_row(
            &format!(
                "SELECT id, harga FROM shs WHERE tahun_anggaran_id = ?1 AND {} = ?2
                 ORDER BY CASE sumber WHEN 'resmi' THEN 0 ELSE 1 END, id LIMIT 1",
                kolom
            ),
            params![tahun_tujuan, nilai],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())
    };
    if let Some(sipd) = id_sipd.filter(|s| !s.is_empty()) {
        if let Some(hit) = cari("id_sipd", &sipd)? {
            return Ok(Some(hit));
        }
    }
    cari("kode", &kode)
}

/// Sumber dana terikat tahun → cari kode yang sama di tahun tujuan, lalu namanya. Kodenya bisa
/// berbeda bila daftar SIPD baru diimpor di salah satu tahun.
fn petakan_sumber_dana(conn: &Connection, sd_id: Option<i64>, tahun_tujuan: i64) -> Result<Option<i64>, String> {
    let Some(id) = sd_id else { return Ok(None) };
    let kode = conn
        .query_row(
            "SELECT t.id FROM sumber_dana s
             JOIN sumber_dana t ON t.kode = s.kode AND t.tahun_anggaran_id = ?2
             WHERE s.id = ?1 LIMIT 1",
            params![id, tahun_tujuan],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if kode.is_some() {
        return Ok(kode);
    }
    let nama: Option<String> = conn
        .query_row("SELECT nama FROM sumber_dana WHERE id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    nama.map_or(Ok(None), |n| cari_sumber_dana(conn, tahun_tujuan, &n)).map_err(|e| e.to_string())
}

fn t(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(|s| s.to_string())
}

pub fn salin(conn: &Connection, opsi: OpsiSalin) -> Result<HasilSalin, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let (label, data, penuh) = muat_snapshot(conn, &opsi.sumber)?;
    if !penuh {
        return Err("Penetapan format lama hanya menyimpan total per sub kegiatan, jadi rinciannya tidak bisa disalin.".into());
    }
    let tahun_tujuan: i64 = conn
        .query_row(
            "SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1",
            params![opsi.anggaran_tujuan_id],
            |r| r.get(0),
        )
        .map_err(e)?;

    let tx = conn.unchecked_transaction().map_err(e)?;

    // Titik simpan sebelum menyalin (dilewati bila anggaran tujuan kosong)
    if !ruang_kerja::baca_isi(&tx, opsi.anggaran_tujuan_id)?.sub_kegiatan.is_empty() {
        ruang_kerja::amankan(&tx, opsi.anggaran_tujuan_id, &format!("Sebelum salin dari {}", label))?;
    }

    let mut hasil = HasilSalin::default();
    for sub in data["sub_kegiatan"].as_array().into_iter().flatten() {
        let msk_id = sub["master_sub_kegiatan_id"].as_i64().unwrap_or(0);
        if !opsi.master_sub_kegiatan_ids.contains(&msk_id) {
            continue;
        }
        let nama = format!("{} {}", sub["kode"].as_str().unwrap_or(""), sub["uraian"].as_str().unwrap_or(""));
        let (ask_ada, berisi) = status_tujuan(&tx, opsi.anggaran_tujuan_id, msk_id)?;
        if berisi {
            hasil.sub_dilewati.push(nama);
            continue;
        }
        let ask_id = match ask_ada {
            Some(id) => {
                if opsi.salin_pagu {
                    tx.execute(
                        "UPDATE anggaran_sub_kegiatan SET pagu = ?1 WHERE id = ?2",
                        params![sub["pagu"].as_f64().unwrap_or(0.0), id],
                    ).map_err(e)?;
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO anggaran_sub_kegiatan
                        (anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id, lokasi,
                         waktu_pelaksanaan, keluaran, target_keluaran, bebas_shs)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        opsi.anggaran_tujuan_id,
                        msk_id,
                        if opsi.salin_pagu { sub["pagu"].as_f64().unwrap_or(0.0) } else { 0.0 },
                        petakan_sumber_dana(&tx, sub["sumber_dana_id"].as_i64(), tahun_tujuan)?,
                        t(sub, "lokasi"),
                        t(sub, "waktu_pelaksanaan"),
                        t(sub, "keluaran"),
                        t(sub, "target_keluaran"),
                        sub["bebas_shs"].as_bool().unwrap_or(false),
                    ],
                ).map_err(e)?;
                tx.last_insert_rowid()
            }
        };

        for (i_rek, rek) in sub["rekening"].as_array().into_iter().flatten().enumerate() {
            tx.execute(
                "INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id, urutan) VALUES (?1, ?2, ?3)",
                params![ask_id, rek["rekening_id"].as_i64().unwrap_or(0), i_rek as i64],
            ).map_err(e)?;
            let rr_id = tx.last_insert_rowid();
            for (i_p, peng) in rek["pengelompokan"].as_array().into_iter().flatten().enumerate() {
                tx.execute(
                    "INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, jenis, sumber_dana_id, urutan)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        rr_id,
                        t(peng, "label").unwrap_or_default(),
                        t(peng, "jenis").unwrap_or_else(|| "pengelompokan".into()),
                        petakan_sumber_dana(&tx, peng["sumber_dana_id"].as_i64(), tahun_tujuan)?,
                        i_p as i64
                    ],
                ).map_err(e)?;
                let rp_id = tx.last_insert_rowid();
                for (i_k, ket) in peng["keterangan"].as_array().into_iter().flatten().enumerate() {
                    tx.execute(
                        "INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label, urutan) VALUES (?1, ?2, ?3)",
                        params![rp_id, t(ket, "label").unwrap_or_default(), i_k as i64],
                    ).map_err(e)?;
                    let rk_id = tx.last_insert_rowid();
                    for (i_i, it) in ket["item"].as_array().into_iter().flatten().enumerate() {
                        let mut harga = it["harga"].as_f64().unwrap_or(0.0);
                        let shs_baru = match it["shs_id"].as_i64() {
                            Some(id) => petakan_shs(&tx, id, tahun_tujuan)?,
                            None => None,
                        };
                        match shs_baru {
                            Some((_, harga_shs)) => {
                                if opsi.sesuaikan_harga && (harga_shs - harga).abs() > 1e-6 {
                                    harga = harga_shs;
                                    hasil.item_harga_berubah += 1;
                                }
                            }
                            None if it["shs_id"].as_i64().is_some() => hasil.item_tanpa_shs += 1,
                            None => {}
                        }
                        tx.execute(
                            "INSERT INTO rincian_item
                                (rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan,
                                 koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, realisasi, urutan)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0, ?15)",
                            params![
                                rk_id,
                                shs_baru.map(|(id, _)| id),
                                t(it, "uraian").unwrap_or_default(),
                                t(it, "spesifikasi"),
                                it["volume"].as_f64().unwrap_or(1.0),
                                t(it, "satuan").unwrap_or_default(),
                                it["koef2"].as_f64(), t(it, "satuan2"),
                                it["koef3"].as_f64(), t(it, "satuan3"),
                                it["koef4"].as_f64(), t(it, "satuan4"),
                                harga,
                                it["ppn"].as_f64().unwrap_or(0.0),
                                i_i as i64
                            ],
                        ).map_err(e)?;
                        hasil.item_disalin += 1;
                    }
                }
            }
        }
        hasil.sub_disalin += 1;
    }

    if hasil.sub_disalin > 0 {
        hasil.rekam_id =
            Some(ruang_kerja::amankan(&tx, opsi.anggaran_tujuan_id, &format!("Disalin dari {}", label))?);
    }
    tx.commit().map_err(e)?;
    Ok(hasil)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tahun 2026 (anggaran 1) berisi; tahun 2027 (anggaran 2) kosong.
    fn db_dua_tahun() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (tahun) VALUES (2026), (2027);
             INSERT INTO anggaran (tahun_anggaran_id) VALUES (1), (2);
             INSERT INTO master_program (kode, uraian) VALUES ('1', 'P');
             INSERT INTO master_kegiatan (master_program_id, kode, uraian) VALUES (1, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian)
                VALUES (1, '1.1.1', 'Logistik'), (1, '1.1.2', 'Rapat');
             INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.02.01', 'ATK', 4);
             INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (1, 'PAD', 'PAD'), (2, 'PAD', 'PAD');
             -- SHS 2026 dan padanannya di 2027 (harga naik); Map tidak ada di 2027
             INSERT INTO shs (tahun_anggaran_id, sumber, kode, id_sipd, uraian, satuan, harga) VALUES
                (1, 'resmi', 'K-01', 'S1', 'Kertas A4', 'rim', 50000),
                (1, 'resmi', 'M-01', 'S2', 'Map', 'buah', 2000),
                (2, 'resmi', 'K-01', 'S1', 'Kertas A4', 'rim', 52000);
             INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id, keluaran)
                VALUES (1, 1, 1000000, 1, 'ATK tersedia'), (1, 2, 300000, NULL, NULL);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1), (2, 1);
             INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, sumber_dana_id) VALUES (1, 'ATK', 1), (2, 'Rapat', NULL);
             INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (1, 'Kertas'), (2, 'Snack');
             INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, volume, satuan, harga, ppn, realisasi) VALUES
                (1, 1, 'Kertas A4', 10, 'rim', 50000, 0, 300000),
                (1, 2, 'Map', 5, 'buah', 2000, 0, 0),
                (2, NULL, 'Snack', 20, 'kotak', 15000, 11, 0);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn salin_dari_tahun_lalu_memetakan_shs_dan_sumber_dana() {
        let conn = db_dua_tahun();
        let sumber = Sumber::Sekarang { anggaran_id: 1 };

        let p = pratinjau(&conn, sumber.clone(), 2).unwrap();
        assert!(p.penuh);
        assert_eq!(p.sub_kegiatan.len(), 2);
        assert_eq!(p.sub_kegiatan[0].jumlah_item, 2);
        assert!(!p.sub_kegiatan[0].sudah_ada);

        let h = salin(&conn, OpsiSalin {
            sumber, anggaran_tujuan_id: 2, master_sub_kegiatan_ids: vec![1, 2],
            salin_pagu: true, sesuaikan_harga: true,
        }).unwrap();
        assert_eq!(h.sub_disalin, 2);
        assert_eq!(h.item_disalin, 3);
        assert_eq!(h.item_harga_berubah, 1); // Kertas 50.000 → 52.000
        assert_eq!(h.item_tanpa_shs, 1);     // Map tidak ada di SHS 2027
        assert!(h.rekam_id.is_some());

        // Kertas dipetakan ke SHS 2027 (id 3) dengan harga baru, realisasi kembali 0
        let (shs_id, harga, realisasi): (Option<i64>, f64, f64) = conn.query_row(
            "SELECT ri.shs_id, ri.harga, ri.realisasi FROM rincian_item ri
             JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
             JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
             JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
             JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
             WHERE ask.anggaran_id = 2 AND ri.uraian = 'Kertas A4'",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((shs_id, harga, realisasi), (Some(3), 52000.0, 0.0));

        // Sumber dana dipetakan ke PAD milik 2027 (id 2), pagu & keluaran ikut
        let (sd, pagu, keluaran): (Option<i64>, f64, Option<String>) = conn.query_row(
            "SELECT sumber_dana_id, pagu, keluaran FROM anggaran_sub_kegiatan
             WHERE anggaran_id = 2 AND master_sub_kegiatan_id = 1",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((sd, pagu, keluaran.as_deref()), (Some(2), 1_000_000.0, Some("ATK tersedia")));

        // Data tahun sumber tidak tersentuh
        let realisasi_lama: f64 = conn.query_row(
            "SELECT realisasi FROM rincian_item WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(realisasi_lama, 300000.0);
    }

    #[test]
    fn sumber_dana_berkode_sipd_dicari_lewat_nama() {
        let conn = db_dua_tahun();
        conn.execute("UPDATE sumber_dana SET kode = '1.1', nama = 'PENDAPATAN ASLI DAERAH (PAD)' WHERE id = 1", []).unwrap();
        assert_eq!(petakan_sumber_dana(&conn, Some(1), 2).unwrap(), Some(2));
        conn.execute("UPDATE sumber_dana SET nama = 'Lain', kode = 'Lain' WHERE id = 2", []).unwrap();
        assert_eq!(petakan_sumber_dana(&conn, Some(1), 2).unwrap(), None);
    }

    #[test]
    fn sub_yang_sudah_berisi_dilewati() {
        let conn = db_dua_tahun();
        let opsi = |ids: Vec<i64>| OpsiSalin {
            sumber: Sumber::Sekarang { anggaran_id: 1 }, anggaran_tujuan_id: 2,
            master_sub_kegiatan_ids: ids, salin_pagu: false, sesuaikan_harga: false,
        };
        salin(&conn, opsi(vec![1])).unwrap();
        // Salin ulang: sub 1 sudah berisi → dilewati, sub 2 disalin
        let h = salin(&conn, opsi(vec![1, 2])).unwrap();
        assert_eq!(h.sub_disalin, 1);
        assert_eq!(h.sub_dilewati.len(), 1);
        assert!(h.sub_dilewati[0].contains("Logistik"));
        // Harga tidak disesuaikan bila opsinya mati
        let harga: f64 = conn.query_row(
            "SELECT MAX(harga) FROM rincian_item WHERE uraian = 'Kertas A4'", [], |r| r.get(0)).unwrap();
        assert_eq!(harga, 50000.0);
    }

    #[test]
    fn penetapan_format_lama_ditolak() {
        let conn = db_dua_tahun();
        conn.execute(
            "INSERT INTO penetapan (anggaran_id, jenis, data_json) VALUES (1, 'DPA', '{\"sub_kegiatan\":[]}')",
            [],
        ).unwrap();
        let err = salin(&conn, OpsiSalin {
            sumber: Sumber::Penetapan { id: 1 }, anggaran_tujuan_id: 2,
            master_sub_kegiatan_ids: vec![], salin_pagu: true, sesuaikan_harga: true,
        }).unwrap_err();
        assert!(err.contains("format lama"));
    }
}
