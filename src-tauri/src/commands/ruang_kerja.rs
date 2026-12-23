//! Rekam (commit) dan uji coba (branch).
//!
//! Tabel anggaran_sub_kegiatan dan rincian_* adalah ruang kerja: isinya selalu milik
//! satu cabang, yaitu anggaran utama atau satu uji coba. Saat pindah cabang, isi
//! ruang kerja disimpan ke cabang asal, lalu isi cabang tujuan dimuat. Karena itu
//! semua halaman penyusunan bekerja apa adanya di cabang mana pun.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::commands::tautan_shs;
use crate::models::ruang_kerja::{
    HasilMuat, Isi, IsiItem, IsiKeterangan, IsiPengelompokan, IsiRekening, IsiSubKegiatan, Rekam,
    Ringkasan, RuangKerja, UjiCoba,
};

type Hasil<T> = Result<T, String>;

fn s(e: impl ToString) -> String {
    e.to_string()
}

// ── Baca dan tulis isi ruang kerja ───────────────────────────────────────────

/// Baris anak dikelompokkan menurut id induknya, urutan query dipertahankan.
fn per_induk<T>(
    conn: &Connection,
    sql: &str,
    anggaran_id: i64,
    baca: impl Fn(&Row) -> rusqlite::Result<T>,
) -> Hasil<HashMap<i64, Vec<T>>> {
    let mut stmt = conn.prepare(sql).map_err(s)?;
    let mut rows = stmt.query([anggaran_id]).map_err(s)?;
    let mut hasil: HashMap<i64, Vec<T>> = HashMap::new();
    while let Some(row) = rows.next().map_err(s)? {
        let induk: i64 = row.get("induk").map_err(s)?;
        hasil.entry(induk).or_default().push(baca(row).map_err(s)?);
    }
    Ok(hasil)
}

/// Isi lengkap ruang kerja saat ini.
pub fn baca_isi(conn: &Connection, anggaran_id: i64) -> Hasil<Isi> {
    let mut item = per_induk(
        conn,
        "SELECT ri.*, ri.rincian_keterangan_id AS induk FROM rincian_item ri
         JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
         JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
         JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY ri.urutan, ri.id",
        anggaran_id,
        |r| {
            Ok(IsiItem {
                id: r.get("id")?,
                shs_id: r.get("shs_id")?,
                uraian: r.get("uraian")?,
                spesifikasi: r.get("spesifikasi")?,
                volume: r.get("volume")?,
                satuan: r.get("satuan")?,
                koef2: r.get("koef2")?,
                satuan2: r.get("satuan2")?,
                koef3: r.get("koef3")?,
                satuan3: r.get("satuan3")?,
                koef4: r.get("koef4")?,
                satuan4: r.get("satuan4")?,
                harga: r.get("harga")?,
                ppn: r.get("ppn")?,
                realisasi: r.get("realisasi")?,
                dikunci: r.get("dikunci")?,
                urutan: r.get("urutan")?,
                created_at: r.get("created_at")?,
            })
        },
    )?;
    let mut keterangan = per_induk(
        conn,
        "SELECT rk.*, rk.rincian_pengelompokan_id AS induk FROM rincian_keterangan rk
         JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
         JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY rk.urutan, rk.id",
        anggaran_id,
        |r| {
            Ok(IsiKeterangan {
                id: r.get("id")?,
                label: r.get("label")?,
                urutan: r.get("urutan")?,
                created_at: r.get("created_at")?,
                item: Vec::new(),
            })
        },
    )?;
    let mut pengelompokan = per_induk(
        conn,
        "SELECT rp.*, rp.rincian_rekening_id AS induk FROM rincian_pengelompokan rp
         JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY rp.urutan, rp.id",
        anggaran_id,
        |r| {
            Ok(IsiPengelompokan {
                id: r.get("id")?,
                label: r.get("label")?,
                jenis: r.get("jenis")?,
                sumber_dana_id: r.get("sumber_dana_id")?,
                urutan: r.get("urutan")?,
                created_at: r.get("created_at")?,
                keterangan: Vec::new(),
            })
        },
    )?;
    let mut rekening = per_induk(
        conn,
        "SELECT rr.*, rr.anggaran_sub_kegiatan_id AS induk, r.kode, r.uraian, r.level
         FROM rincian_rekening rr
         JOIN rekening r ON r.id = rr.rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY rr.urutan, rr.id",
        anggaran_id,
        |r| {
            Ok(IsiRekening {
                id: r.get("id")?,
                rekening_id: r.get("rekening_id")?,
                kode: r.get("kode")?,
                uraian: r.get("uraian")?,
                level: r.get("level")?,
                urutan: r.get("urutan")?,
                created_at: r.get("created_at")?,
                pengelompokan: Vec::new(),
            })
        },
    )?;
    let mut sub_kegiatan = per_induk(
        conn,
        "SELECT ask.*, ask.anggaran_id AS induk, m.kode, m.uraian
         FROM anggaran_sub_kegiatan ask
         JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
         WHERE ask.anggaran_id = ?1 ORDER BY ask.id",
        anggaran_id,
        |r| {
            Ok(IsiSubKegiatan {
                id: r.get("id")?,
                master_sub_kegiatan_id: r.get("master_sub_kegiatan_id")?,
                kode: r.get("kode")?,
                uraian: r.get("uraian")?,
                pagu: r.get("pagu")?,
                total_rincian: 0.0,
                sumber_dana_id: r.get("sumber_dana_id")?,
                lokasi: r.get("lokasi")?,
                waktu_pelaksanaan: r.get("waktu_pelaksanaan")?,
                keluaran: r.get("keluaran")?,
                target_keluaran: r.get("target_keluaran")?,
                bebas_shs: r.get("bebas_shs")?,
                created_at: r.get("created_at")?,
                rekening: Vec::new(),
            })
        },
    )?
    .remove(&anggaran_id)
    .unwrap_or_default();

    for sub in &mut sub_kegiatan {
        sub.rekening = rekening.remove(&sub.id).unwrap_or_default();
        for rek in &mut sub.rekening {
            rek.pengelompokan = pengelompokan.remove(&rek.id).unwrap_or_default();
            for pg in &mut rek.pengelompokan {
                pg.keterangan = keterangan.remove(&pg.id).unwrap_or_default();
                for ket in &mut pg.keterangan {
                    ket.item = item.remove(&ket.id).unwrap_or_default();
                }
            }
        }
        sub.total_rincian = sub.semua_item().map(IsiItem::total).sum();
    }
    Ok(Isi { sub_kegiatan })
}

/// Hapus sub kegiatan beserta seluruh rinciannya. `syarat` menyaring baris
/// anggaran_sub_kegiatan (alias ask) dengan satu parameter.
fn kosongkan(conn: &Connection, syarat: &str, id: i64) -> Hasil<()> {
    let sub = format!("SELECT ask.id FROM anggaran_sub_kegiatan ask WHERE {syarat}");
    let rek = format!("SELECT id FROM rincian_rekening WHERE anggaran_sub_kegiatan_id IN ({sub})");
    let pg = format!("SELECT id FROM rincian_pengelompokan WHERE rincian_rekening_id IN ({rek})");
    let ket = format!("SELECT id FROM rincian_keterangan WHERE rincian_pengelompokan_id IN ({pg})");
    for sql in [
        format!("DELETE FROM rincian_item WHERE rincian_keterangan_id IN ({ket})"),
        format!("DELETE FROM rincian_keterangan WHERE rincian_pengelompokan_id IN ({pg})"),
        format!("DELETE FROM rincian_pengelompokan WHERE rincian_rekening_id IN ({rek})"),
        format!("DELETE FROM rincian_rekening WHERE anggaran_sub_kegiatan_id IN ({sub})"),
        format!("DELETE FROM anggaran_sub_kegiatan WHERE id IN ({sub})"),
    ] {
        conn.execute(&sql, [id]).map_err(s)?;
    }
    Ok(())
}

pub fn hapus_sub_kegiatan(conn: &Connection, id: i64) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    kosongkan(&tx, "ask.id = ?1", id)?;
    tx.commit().map_err(s)
}

fn ada(conn: &Connection, tabel: &str, id: i64) -> Hasil<bool> {
    conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {tabel} WHERE id = ?1)"), [id], |r| r.get(0))
        .map_err(s)
}

/// None kalau baris yang dirujuk sudah dihapus dari master.
fn masih_ada(conn: &Connection, tabel: &str, id: Option<i64>) -> Hasil<Option<i64>> {
    match id {
        Some(i) if ada(conn, tabel, i)? => Ok(Some(i)),
        _ => Ok(None),
    }
}

fn cari_master_sub_kegiatan(conn: &Connection, sub: &IsiSubKegiatan) -> Hasil<i64> {
    if ada(conn, "master_sub_kegiatan", sub.master_sub_kegiatan_id)? {
        return Ok(sub.master_sub_kegiatan_id);
    }
    conn.query_row(
        "SELECT id FROM master_sub_kegiatan WHERE kode = ?1 ORDER BY aktif DESC, id LIMIT 1",
        [&sub.kode],
        |r| r.get(0),
    )
    .optional()
    .map_err(s)?
    .ok_or_else(|| {
        format!(
            "Sub kegiatan {} {} sudah dihapus dari Master Data. Tambahkan lagi dengan kode yang sama, lalu ulangi.",
            sub.kode, sub.uraian
        )
    })
}

fn cari_rekening(conn: &Connection, rek: &IsiRekening) -> Hasil<i64> {
    if ada(conn, "rekening", rek.rekening_id)? {
        return Ok(rek.rekening_id);
    }
    conn.execute(
        "INSERT OR IGNORE INTO rekening (kode, uraian, level) VALUES (?1, ?2, ?3)",
        params![rek.kode, rek.uraian, rek.level],
    )
    .map_err(s)?;
    conn.query_row("SELECT id FROM rekening WHERE kode = ?1", [&rek.kode], |r| r.get(0)).map_err(s)
}

/// Ganti isi ruang kerja. Mengembalikan jumlah item yang tautan SHS-nya dilepas.
fn tulis_isi(conn: &Connection, anggaran_id: i64, isi: &Isi) -> Hasil<i64> {
    kosongkan(conn, "ask.anggaran_id = ?1", anggaran_id)?;
    let mut shs_dilepas = 0;
    for sub in &isi.sub_kegiatan {
        conn.execute(
            "INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id,
                lokasi, waktu_pelaksanaan, keluaran, target_keluaran, bebas_shs, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                sub.id, anggaran_id, cari_master_sub_kegiatan(conn, sub)?, sub.pagu,
                masih_ada(conn, "sumber_dana", sub.sumber_dana_id)?, sub.lokasi, sub.waktu_pelaksanaan,
                sub.keluaran, sub.target_keluaran, sub.bebas_shs, sub.created_at
            ],
        )
        .map_err(s)?;
        for rek in &sub.rekening {
            conn.execute(
                "INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id, urutan, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![rek.id, sub.id, cari_rekening(conn, rek)?, rek.urutan, rek.created_at],
            )
            .map_err(s)?;
            for pg in &rek.pengelompokan {
                conn.execute(
                    "INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, jenis, sumber_dana_id, urutan, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        pg.id, rek.id, pg.label, pg.jenis,
                        masih_ada(conn, "sumber_dana", pg.sumber_dana_id)?, pg.urutan, pg.created_at
                    ],
                )
                .map_err(s)?;
                for ket in &pg.keterangan {
                    conn.execute(
                        "INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label, urutan, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![ket.id, pg.id, ket.label, ket.urutan, ket.created_at],
                    )
                    .map_err(s)?;
                    for i in &ket.item {
                        let shs_id = masih_ada(conn, "shs", i.shs_id)?;
                        if shs_id != i.shs_id {
                            shs_dilepas += 1;
                        }
                        conn.execute(
                            "INSERT INTO rincian_item (id, rincian_keterangan_id, shs_id, uraian, spesifikasi, volume,
                                satuan, koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, realisasi,
                                dikunci, urutan, created_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                            params![
                                i.id, ket.id, shs_id, i.uraian, i.spesifikasi, i.volume, i.satuan, i.koef2,
                                i.satuan2, i.koef3, i.satuan3, i.koef4, i.satuan4, i.harga, i.ppn, i.realisasi,
                                i.dikunci, i.urutan, i.created_at
                            ],
                        )
                        .map_err(s)?;
                    }
                }
            }
        }
    }
    Ok(shs_dilepas)
}

/// Muat isi ke ruang kerja dengan realisasi menurut anggaran utama, bukan menurut
/// saat isi itu disimpan: realisasi adalah kejadian nyata, bukan bagian rencana.
fn muat(conn: &Connection, anggaran_id: i64, mut isi: Isi, utama: &Isi) -> Hasil<HasilMuat> {
    let mut nyata: HashMap<i64, f64> = utama.semua_item().map(|i| (i.id, i.realisasi)).collect();
    for item in isi.semua_item_mut() {
        if let Some(r) = nyata.remove(&item.id) {
            item.realisasi = r;
        }
    }
    let shs_dilepas = tulis_isi(conn, anggaran_id, &isi)?;
    // SHS bisa bertambah sejak isi ini disimpan
    tautan_shs::cocokkan(conn, anggaran_id).map_err(s)?;
    Ok(HasilMuat {
        shs_dilepas,
        realisasi_hilang: nyata.values().filter(|r| **r > 0.0).count() as i64,
    })
}

// ── Cabang ───────────────────────────────────────────────────────────────────

fn ke_json(isi: &Isi) -> Hasil<String> {
    serde_json::to_string(isi).map_err(s)
}

pub fn dari_json(json: &str) -> Hasil<Isi> {
    Isi::dari_json(json).map_err(|e| format!("Isi yang tersimpan tidak bisa dibaca: {e}"))
}

pub fn uji_coba_aktif(conn: &Connection, anggaran_id: i64) -> Hasil<Option<i64>> {
    conn.query_row("SELECT uji_coba_aktif_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(s)
}

/// Isi anggaran utama, baik sedang dikerjakan maupun sedang disimpan.
fn isi_utama(conn: &Connection, anggaran_id: i64) -> Hasil<Isi> {
    if uji_coba_aktif(conn, anggaran_id)?.is_none() {
        return baca_isi(conn, anggaran_id);
    }
    let json: Option<String> = conn
        .query_row("SELECT isi_utama_json FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(s)?;
    dari_json(&json.ok_or("Isi anggaran utama tidak ditemukan")?)
}

fn simpan_isi_uji_coba(conn: &Connection, id: i64, isi: &Isi) -> Hasil<()> {
    let r = isi.ringkasan();
    conn.execute(
        "UPDATE uji_coba SET data_json = ?2, total_pagu = ?3, total_rincian = ?4, jumlah_sub_kegiatan = ?5,
            jumlah_item = ?6, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![id, ke_json(isi)?, r.total_pagu, r.total_rincian, r.jumlah_sub_kegiatan, r.jumlah_item],
    )
    .map_err(s)?;
    Ok(())
}

/// Simpan isi ruang kerja ke cabang yang sedang aktif.
fn simpan_cabang_aktif(conn: &Connection, anggaran_id: i64) -> Hasil<()> {
    let isi = baca_isi(conn, anggaran_id)?;
    match uji_coba_aktif(conn, anggaran_id)? {
        Some(id) => simpan_isi_uji_coba(conn, id, &isi),
        None => {
            conn.execute(
                "UPDATE anggaran SET isi_utama_json = ?2 WHERE id = ?1",
                params![anggaran_id, ke_json(&isi)?],
            )
            .map_err(s)?;
            Ok(())
        }
    }
}

fn tandai_aktif(conn: &Connection, anggaran_id: i64, uji_coba_id: Option<i64>) -> Hasil<()> {
    // Salinan anggaran utama hanya ada selama uji coba aktif, supaya tidak pernah
    // ada dua versi yang sama-sama mengaku sebagai anggaran utama.
    conn.execute(
        "UPDATE anggaran SET uji_coba_aktif_id = ?2,
            isi_utama_json = CASE WHEN ?2 IS NULL THEN NULL ELSE isi_utama_json END
         WHERE id = ?1",
        params![anggaran_id, uji_coba_id],
    )
    .map_err(s)?;
    Ok(())
}

fn pindah(conn: &Connection, anggaran_id: i64, tujuan: Option<i64>) -> Hasil<HasilMuat> {
    if uji_coba_aktif(conn, anggaran_id)? == tujuan {
        return Ok(HasilMuat::default());
    }
    simpan_cabang_aktif(conn, anggaran_id)?;
    let utama = isi_utama(conn, anggaran_id)?;
    let hasil = match tujuan {
        None => muat(conn, anggaran_id, utama.clone(), &utama)?,
        Some(id) => {
            let json: String = conn
                .query_row(
                    "SELECT data_json FROM uji_coba WHERE id = ?1 AND anggaran_id = ?2",
                    [id, anggaran_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(s)?
                .ok_or("Uji coba tidak ditemukan")?;
            // Item berealisasi yang tidak ada di uji coba bukan kehilangan:
            // anggaran utama tidak berubah.
            HasilMuat { realisasi_hilang: 0, ..muat(conn, anggaran_id, dari_json(&json)?, &utama)? }
        }
    };
    tandai_aktif(conn, anggaran_id, tujuan)?;
    Ok(hasil)
}

fn uji_coba_by_id(conn: &Connection, id: i64) -> Hasil<UjiCoba> {
    conn.query_row("SELECT * FROM uji_coba WHERE id = ?1", [id], baca_uji_coba)
        .optional()
        .map_err(s)?
        .ok_or_else(|| "Uji coba tidak ditemukan".to_string())
}

fn baca_ringkasan(r: &Row) -> rusqlite::Result<Ringkasan> {
    Ok(Ringkasan {
        total_pagu: r.get("total_pagu")?,
        total_rincian: r.get("total_rincian")?,
        jumlah_sub_kegiatan: r.get("jumlah_sub_kegiatan")?,
        jumlah_item: r.get("jumlah_item")?,
    })
}

fn baca_uji_coba(r: &Row) -> rusqlite::Result<UjiCoba> {
    Ok(UjiCoba {
        id: r.get("id")?,
        anggaran_id: r.get("anggaran_id")?,
        nama: r.get("nama")?,
        rekam_dasar_id: r.get("rekam_dasar_id")?,
        ringkasan: baca_ringkasan(r)?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

fn baca_rekam(r: &Row) -> rusqlite::Result<Rekam> {
    Ok(Rekam {
        id: r.get("id")?,
        anggaran_id: r.get("anggaran_id")?,
        uji_coba_id: r.get("uji_coba_id")?,
        induk_id: r.get("induk_id")?,
        pesan: r.get("pesan")?,
        jenis: r.get("jenis")?,
        tahap: r.get("tahap")?,
        ringkasan: baca_ringkasan(r)?,
        created_at: r.get("created_at")?,
    })
}

// ── Rekam ────────────────────────────────────────────────────────────────────

pub fn rekam_by_id(conn: &Connection, id: i64) -> Hasil<(Rekam, Isi)> {
    let (rekam, json) = conn
        .query_row("SELECT * FROM rekam WHERE id = ?1", [id], |r| {
            Ok((baca_rekam(r)?, r.get::<_, String>("data_json")?))
        })
        .optional()
        .map_err(s)?
        .ok_or("Rekam tidak ditemukan")?;
    Ok((rekam, dari_json(&json)?))
}

/// Rekam terakhir di cabang yang sedang aktif. Uji coba yang belum punya rekam
/// sendiri memakai rekam dasarnya.
fn rekam_terakhir(conn: &Connection, anggaran_id: i64) -> Hasil<Option<i64>> {
    let aktif = uji_coba_aktif(conn, anggaran_id)?;
    let sendiri: Option<i64> = conn
        .query_row(
            "SELECT MAX(id) FROM rekam WHERE anggaran_id = ?1 AND uji_coba_id IS ?2",
            params![anggaran_id, aktif],
            |r| r.get(0),
        )
        .map_err(s)?;
    match (sendiri, aktif) {
        (None, Some(id)) => Ok(uji_coba_by_id(conn, id)?.rekam_dasar_id),
        _ => Ok(sendiri),
    }
}

/// Id rekam terakhir kalau isinya sama dengan ruang kerja.
fn rekam_yang_sama(conn: &Connection, anggaran_id: i64, isi: &Isi) -> Hasil<Option<i64>> {
    match rekam_terakhir(conn, anggaran_id)? {
        Some(id) if rekam_by_id(conn, id)?.1.sama_rencana(isi) => Ok(Some(id)),
        _ => Ok(None),
    }
}

pub fn simpan_rekam(conn: &Connection, anggaran_id: i64, isi: &Isi, pesan: Option<&str>, jenis: &str) -> Hasil<i64> {
    let r = isi.ringkasan();
    conn.execute(
        "INSERT INTO rekam (anggaran_id, uji_coba_id, induk_id, pesan, jenis, data_json,
            total_pagu, total_rincian, jumlah_sub_kegiatan, jumlah_item, tahap)
         SELECT id, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, tahap FROM anggaran WHERE id = ?1",
        params![
            anggaran_id, uji_coba_aktif(conn, anggaran_id)?, rekam_terakhir(conn, anggaran_id)?, pesan, jenis,
            ke_json(isi)?, r.total_pagu, r.total_rincian, r.jumlah_sub_kegiatan, r.jumlah_item
        ],
    )
    .map_err(s)?;
    Ok(conn.last_insert_rowid())
}

/// Pastikan isi ruang kerja sudah punya rekam, tanpa membuat rekam kembar.
pub fn amankan(conn: &Connection, anggaran_id: i64, pesan: &str) -> Hasil<i64> {
    let isi = baca_isi(conn, anggaran_id)?;
    match rekam_yang_sama(conn, anggaran_id, &isi)? {
        Some(id) => Ok(id),
        None => simpan_rekam(conn, anggaran_id, &isi, Some(pesan), "otomatis"),
    }
}

pub fn rekam(conn: &Connection, anggaran_id: i64, pesan: Option<String>) -> Hasil<i64> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let isi = baca_isi(&tx, anggaran_id)?;
    if rekam_yang_sama(&tx, anggaran_id, &isi)?.is_some() {
        return Err("Tidak ada perubahan sejak rekam terakhir".into());
    }
    let pesan = pesan.as_deref().map(str::trim).filter(|p| !p.is_empty());
    let id = simpan_rekam(&tx, anggaran_id, &isi, pesan, "manual")?;
    tx.commit().map_err(s)?;
    Ok(id)
}

/// Kembalikan ruang kerja ke isi sebuah rekam, di cabang yang sedang aktif. Isi
/// sebelumnya direkam dulu, sehingga selalu bisa dibatalkan.
pub fn pulihkan_rekam(conn: &Connection, id: i64) -> Hasil<HasilMuat> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let (rekam, isi) = rekam_by_id(&tx, id)?;
    let anggaran_id = rekam.anggaran_id;
    amankan(&tx, anggaran_id, "Sebelum memulihkan rekam lama")?;
    let utama = isi_utama(&tx, anggaran_id)?;
    let mut hasil = muat(&tx, anggaran_id, isi, &utama)?;
    if uji_coba_aktif(&tx, anggaran_id)?.is_some() {
        hasil.realisasi_hilang = 0;
    }
    tx.commit().map_err(s)?;
    Ok(hasil)
}

pub fn hapus_rekam(conn: &Connection, id: i64) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let bertag: bool = tx
        .query_row("SELECT EXISTS(SELECT 1 FROM penetapan WHERE rekam_id = ?1)", [id], |r| r.get(0))
        .map_err(s)?;
    if bertag || rekam_by_id(&tx, id)?.0.jenis == "penetapan" {
        return Err("Rekam yang diberi tag resmi tidak bisa dihapus karena menjadi riwayat resmi".into());
    }
    // Rekam sesudahnya disambungkan ke induk rekam yang dihapus
    tx.execute(
        "UPDATE rekam SET induk_id = (SELECT induk_id FROM rekam WHERE id = ?1) WHERE induk_id = ?1",
        [id],
    )
    .map_err(s)?;
    tx.execute("DELETE FROM rekam WHERE id = ?1", [id]).map_err(s)?;
    tx.commit().map_err(s)
}

// ── Uji coba ─────────────────────────────────────────────────────────────────

fn nama_bersih(nama: &str) -> Hasil<&str> {
    match nama.trim() {
        "" => Err("Nama uji coba belum diisi".into()),
        n => Ok(n),
    }
}

/// Buat uji coba dari isi ruang kerja saat ini, atau dari sebuah rekam, lalu
/// langsung pindah ke sana.
pub fn buat_uji_coba(conn: &Connection, anggaran_id: i64, nama: &str, dari_rekam_id: Option<i64>) -> Hasil<i64> {
    let nama = nama_bersih(nama)?;
    let tx = conn.unchecked_transaction().map_err(s)?;
    let dasar_id = match dari_rekam_id {
        Some(id) => id,
        None => amankan(&tx, anggaran_id, &format!("Dasar uji coba \"{nama}\""))?,
    };
    let (dasar, isi) = rekam_by_id(&tx, dasar_id)?;
    if dasar.anggaran_id != anggaran_id {
        return Err("Rekam itu milik tahun anggaran lain".into());
    }
    tx.execute(
        "INSERT INTO uji_coba (anggaran_id, nama, rekam_dasar_id, data_json) VALUES (?1, ?2, ?3, '')",
        params![anggaran_id, nama, dasar_id],
    )
    .map_err(s)?;
    let id = tx.last_insert_rowid();
    simpan_isi_uji_coba(&tx, id, &isi)?;
    pindah(&tx, anggaran_id, Some(id))?;
    tx.commit().map_err(s)?;
    Ok(id)
}

/// `uji_coba_id` None berarti kembali ke anggaran utama.
pub fn pindah_uji_coba(conn: &Connection, anggaran_id: i64, uji_coba_id: Option<i64>) -> Hasil<HasilMuat> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let hasil = pindah(&tx, anggaran_id, uji_coba_id)?;
    tx.commit().map_err(s)?;
    Ok(hasil)
}

pub fn ubah_nama_uji_coba(conn: &Connection, id: i64, nama: &str) -> Hasil<()> {
    conn.execute("UPDATE uji_coba SET nama = ?2 WHERE id = ?1", params![id, nama_bersih(nama)?])
        .map_err(s)?;
    Ok(())
}

/// Jadikan isi uji coba sebagai isi anggaran utama. Uji cobanya tetap ada, dan isi
/// anggaran utama sebelumnya tersimpan sebagai rekam.
pub fn terapkan_uji_coba(conn: &Connection, id: i64) -> Hasil<HasilMuat> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let UjiCoba { anggaran_id, nama, .. } = uji_coba_by_id(&tx, id)?;
    pindah(&tx, anggaran_id, None)?;
    amankan(&tx, anggaran_id, &format!("Sebelum menerapkan uji coba \"{nama}\""))?;
    let json: String = tx
        .query_row("SELECT data_json FROM uji_coba WHERE id = ?1", [id], |r| r.get(0))
        .map_err(s)?;
    let utama = baca_isi(&tx, anggaran_id)?;
    let hasil = muat(&tx, anggaran_id, dari_json(&json)?, &utama)?;
    amankan(&tx, anggaran_id, &format!("Menerapkan uji coba \"{nama}\""))?;
    tx.commit().map_err(s)?;
    Ok(hasil)
}

/// Hapus uji coba beserta semua rekamnya. Anggaran utama tidak tersentuh.
pub fn buang_uji_coba(conn: &Connection, id: i64) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    let anggaran_id = uji_coba_by_id(&tx, id)?.anggaran_id;
    if uji_coba_aktif(&tx, anggaran_id)? == Some(id) {
        pindah(&tx, anggaran_id, None)?;
    }
    tx.execute("DELETE FROM rekam WHERE uji_coba_id = ?1", [id]).map_err(s)?;
    tx.execute("DELETE FROM uji_coba WHERE id = ?1", [id]).map_err(s)?;
    tx.commit().map_err(s)
}

/// Semua rekam satu anggaran, terbaru di atas, dari semua cabang.
pub fn get_rekam(conn: &Connection, anggaran_id: i64) -> Hasil<Vec<Rekam>> {
    conn.prepare("SELECT * FROM rekam WHERE anggaran_id = ?1 ORDER BY id DESC")
        .map_err(s)?
        .query_map([anggaran_id], baca_rekam)
        .map_err(s)?
        .collect::<Result<_, _>>()
        .map_err(s)
}

pub fn get_ruang_kerja(conn: &Connection, anggaran_id: i64) -> Hasil<RuangKerja> {
    let aktif = uji_coba_aktif(conn, anggaran_id)?;
    let isi = baca_isi(conn, anggaran_id)?;
    let utama = match aktif {
        None => isi.ringkasan(),
        Some(_) => isi_utama(conn, anggaran_id)?.ringkasan(),
    };
    let mut uji_coba: Vec<UjiCoba> = conn
        .prepare("SELECT * FROM uji_coba WHERE anggaran_id = ?1 ORDER BY id")
        .map_err(s)?
        .query_map([anggaran_id], baca_uji_coba)
        .map_err(s)?
        .collect::<Result<_, _>>()
        .map_err(s)?;
    if let Some(u) = uji_coba.iter_mut().find(|u| Some(u.id) == aktif) {
        u.ringkasan = isi.ringkasan();
    }
    Ok(RuangKerja {
        uji_coba_aktif_id: aktif,
        utama,
        uji_coba,
        rekam: get_rekam(conn, anggaran_id)?,
        belum_direkam: rekam_yang_sama(conn, anggaran_id, &isi)?.is_none(),
    })
}

/// Uji coba yang sedang dikerjakan, untuk penanda di semua halaman.
pub fn get_uji_coba_aktif(conn: &Connection, anggaran_id: i64) -> Hasil<Option<UjiCoba>> {
    uji_coba_aktif(conn, anggaran_id)?.map(|id| uji_coba_by_id(conn, id)).transpose()
}

/// Untuk tindakan yang mencatat kenyataan atau riwayat resmi, bukan rencana.
pub fn wajib_di_utama(conn: &Connection, anggaran_id: i64, tindakan: &str) -> Hasil<()> {
    match get_uji_coba_aktif(conn, anggaran_id)? {
        None => Ok(()),
        Some(u) => Err(format!(
            "{tindakan} hanya di anggaran utama. Anda sedang di uji coba \"{}\".",
            u.nama
        )),
    }
}
