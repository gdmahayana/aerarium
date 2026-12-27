//! Hubungan item rincian dengan SHS: mencocokkan item yang sudah ada saat SHS baru
//! masuk, dan menyamakan harga item dengan harga SHS bila diminta.
//!
//! Pencocokan hanya mengisi tautan. Harga item tidak pernah berubah tanpa diminta,
//! karena itu mengubah total RKA.

use std::collections::{hash_map::Entry, HashMap, HashSet};

use rusqlite::{params, params_from_iter, Connection};
use serde::Serialize;

use super::nama_tahun::{uraian, TAHUN_ANGGARAN};
use super::nomenklatur::kunci_kode;
use super::ruang_kerja;
use crate::db::migrasi::kolom_ada;

/// Rekening `r` yang angkanya berasal dari perhitungan gaji, bukan dari SHS: Gaji dan
/// Tunjangan ASN (5.1.01.01) dan Tambahan Penghasilan ASN (5.1.01.02).
pub const REKENING_GAJI: &str = "r.kode GLOB '5.1.01.0[12]*'";

/// Sama seperti `REKENING_GAJI`, untuk kode yang sudah dibaca.
pub fn rekening_gaji(kode: &str) -> bool {
    kode.starts_with("5.1.01.01") || kode.starts_with("5.1.01.02")
}

/// Item `ri` sampai sub kegiatan `ask`, dengan rekeningnya `r`.
pub(super) const ITEM_SAMPAI_SUB: &str = "rincian_item ri
    JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
    JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
    JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
    JOIN rekening r ON r.id = rr.rekening_id
    JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id";

// ── Pencocokan ───────────────────────────────────────────────────────────────

struct Shs {
    id: i64,
    harga: f64,
    resmi: bool,
    rekening: Vec<String>,
    kelompok: String,
    /// SHS rencana dari usulan yang sudah diajukan
    usulan: bool,
}

/// SHS setahun, dicari dari uraian, spesifikasi, dan satuan.
pub struct DaftarShs {
    isi: HashMap<Kunci, Vec<Shs>>,
    usulan: KelompokUsulan,
}

pub(super) type Kunci = (String, String, String);

/// Kode kelompok yang sama, atau salah satunya tidak diketahui.
pub(super) fn kelompok_sama(a: &str, b: &str) -> bool {
    a.trim().is_empty() || b.trim().is_empty() || kunci_kode(a) == kunci_kode(b)
}

/// Kelompok aset menurut usulan yang sudah diajukan, per item dan rekening. Item yang
/// diusulkan ulang karena salah kelompok tidak boleh tertaut ke SHS di kelompok lamanya.
struct KelompokUsulan(HashMap<(Kunci, String), Vec<String>>);

impl KelompokUsulan {
    fn muat(conn: &Connection, tahun_id: i64) -> rusqlite::Result<Self> {
        // Migrasi lama ikut mencocokkan SHS, sebelum tabel usulan ada
        if !kolom_ada(conn, "usulan_shs_item", "resmi_id")? {
            return Ok(Self(HashMap::new()));
        }
        let mut peta: HashMap<_, Vec<String>> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT i.uraian, i.spesifikasi, i.satuan, i.kode, i.rekening, i.rekening2
             FROM usulan_shs_item i JOIN usulan_shs u ON u.id = i.usulan_id
             WHERE u.tahun_anggaran_id = ?1 AND u.diajukan = 1 AND TRIM(i.kode) <> ''
               AND NOT EXISTS (SELECT 1 FROM shs WHERE shs.id = i.resmi_id)",
        )?;
        let mut baris = stmt.query([tahun_id])?;
        while let Some(r) = baris.next()? {
            let k = kunci(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?);
            for i in 4..6 {
                let rekening: String = r.get(i)?;
                if !rekening.trim().is_empty() {
                    peta.entry((k.clone(), kunci_kode(&rekening))).or_default().push(r.get(3)?);
                }
            }
        }
        Ok(Self(peta))
    }

    fn cocok(&self, item: &Kunci, rekening: &str, kelompok: &str) -> bool {
        self.0
            .get(&(item.clone(), kunci_kode(rekening)))
            .is_none_or(|diusulkan| diusulkan.iter().any(|k| kelompok_sama(k, kelompok)))
    }
}

fn teks_kunci(s: &str) -> String {
    s.split_whitespace().collect::<String>().to_lowercase()
}

pub(super) fn kunci(uraian: &str, spesifikasi: &str, satuan: &str) -> Kunci {
    let spesifikasi = teks_kunci(spesifikasi);
    let spesifikasi = if spesifikasi == "-" { String::new() } else { spesifikasi };
    (teks_kunci(uraian), spesifikasi, teks_kunci(satuan))
}

pub(super) fn harga_sama(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

/// Syarat SQL: SHS `s` berasal dari usulan. Kolomnya belum ada saat migrasi lama berjalan.
fn dari_usulan(conn: &Connection) -> rusqlite::Result<&'static str> {
    Ok(if kolom_ada(conn, "shs", "usulan_item")? { "s.usulan_item IS NOT NULL" } else { "0" })
}

/// Sisakan yang memenuhi syarat, kecuali kalau tidak ada satu pun.
fn utamakan<'a>(calon: Vec<&'a Shs>, syarat: impl Fn(&Shs) -> bool) -> Vec<&'a Shs> {
    let cocok: Vec<&Shs> = calon.iter().copied().filter(|s| syarat(s)).collect();
    if cocok.is_empty() { calon } else { cocok }
}

impl DaftarShs {
    pub fn muat(conn: &Connection, tahun_id: i64) -> rusqlite::Result<Self> {
        let mut peta: HashMap<_, Vec<Shs>> = HashMap::new();
        // Harga 0 berarti harganya tidak terbaca saat diimpor
        let mut stmt = conn.prepare(&format!(
            "SELECT s.id, s.uraian, COALESCE(s.spesifikasi, ''), s.satuan, s.harga, s.sumber = 'resmi',
                    COALESCE((SELECT GROUP_CONCAT(sr.kode_rekening) FROM shs_rekening sr WHERE sr.shs_id = s.id),
                             s.kode_rekening, ''),
                    COALESCE(s.kode_kelompok, ''), {}
             FROM shs s WHERE s.tahun_anggaran_id = ?1 AND s.harga > 0 ORDER BY s.id",
            dari_usulan(conn)?
        ))?;
        let mut baris = stmt.query([tahun_id])?;
        while let Some(r) = baris.next()? {
            let rekening: String = r.get(6)?;
            peta.entry(kunci(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?))
                .or_default()
                .push(Shs {
                    id: r.get(0)?,
                    harga: r.get(4)?,
                    resmi: r.get(5)?,
                    rekening: rekening.split(',').map(|k| k.trim().to_string()).collect(),
                    kelompok: r.get(7)?,
                    usulan: r.get(8)?,
                });
        }
        Ok(Self { isi: peta, usulan: KelompokUsulan::muat(conn, tahun_id)? })
    }

    /// SHS untuk sebuah item. SHS resmi didahulukan, lalu yang harganya sama, lalu yang
    /// rekeningnya sama. None bila yang tersisa masih berbeda-beda harganya: lebih baik
    /// dipilih sendiri daripada ditebak. Kalau itemnya sudah diusulkan, SHS di kelompok
    /// lain tidak dipakai, dan harga baru yang diajukan tidak ditarik ke harga resmi lama.
    pub fn cari(
        &self, uraian: &str, spesifikasi: &str, satuan: &[&str], harga: f64, rekening: &str, hanya_resmi: bool,
    ) -> Option<i64> {
        let calon: Vec<&Shs> = satuan
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| kunci(uraian, spesifikasi, s))
            .collect::<HashSet<_>>()
            .iter()
            .filter_map(|k| self.isi.get(k).map(|daftar| (k, daftar)))
            .flat_map(|(k, daftar)| daftar.iter().filter(move |s| self.usulan.cocok(k, rekening, &s.kelompok)))
            .filter(|s| s.resmi || !hanya_resmi)
            .collect();
        let terbit = calon.iter().any(|s| s.resmi && harga_sama(s.harga, harga));
        let calon = utamakan(calon, |s| !terbit && s.usulan && harga_sama(s.harga, harga));
        let calon = utamakan(calon, |s| s.resmi);
        let calon = utamakan(calon, |s| harga_sama(s.harga, harga));
        let calon = utamakan(calon, |s| s.rekening.iter().any(|k| k == rekening));
        let pertama = calon.iter().min_by_key(|s| s.id)?;
        calon.iter().all(|s| harga_sama(s.harga, pertama.harga)).then_some(pertama.id)
    }
}

/// Hubungkan item yang belum memakai SHS resmi dengan SHS yang uraian, spesifikasi, dan
/// satuannya sama. Tautan ke SHS resmi yang sudah ada tidak diubah, kecuali item itu sudah
/// diajukan di kelompok aset lain. Tautan ke SHS rencana dari usulan juga tetap, sampai
/// `usulan_shs::sinkron` mengeluarkannya karena harganya terbit. Mengembalikan jumlah item
/// yang baru terhubung.
pub fn cocokkan(conn: &Connection, anggaran_id: i64) -> rusqlite::Result<usize> {
    struct Calon {
        id: i64,
        uraian: String,
        spesifikasi: String,
        satuan: [String; 4],
        harga: f64,
        rekening: String,
        sumber: Option<String>,
        kelompok: String,
    }
    let tahun_id: i64 =
        conn.query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))?;
    let usulan = KelompokUsulan::muat(conn, tahun_id)?;
    let calon: Vec<Calon> = conn
        .prepare(&format!(
            "SELECT ri.id, ri.uraian, COALESCE(ri.spesifikasi, ''), ri.satuan, COALESCE(ri.satuan2, ''),
                    COALESCE(ri.satuan3, ''), COALESCE(ri.satuan4, ''), ri.harga, r.kode, s.sumber,
                    COALESCE(s.kode_kelompok, '')
             FROM {ITEM_SAMPAI_SUB} LEFT JOIN shs s ON s.id = ri.shs_id
             WHERE ask.anggaran_id = ?1 AND ask.bebas_shs = 0 AND NOT ({REKENING_GAJI})
               AND (s.id IS NULL OR (s.sumber <> 'resmi' AND NOT ({})) OR (s.sumber = 'resmi' AND ?2))",
            dari_usulan(conn)?
        ))?
        .query_map(params![anggaran_id, !usulan.0.is_empty()], |r| {
            Ok(Calon {
                id: r.get(0)?,
                uraian: r.get(1)?,
                spesifikasi: r.get(2)?,
                satuan: [r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?],
                harga: r.get(7)?,
                rekening: r.get(8)?,
                sumber: r.get(9)?,
                kelompok: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|c| {
            c.sumber.as_deref() != Some("resmi")
                || c.satuan.iter().any(|s| !usulan.cocok(&kunci(&c.uraian, &c.spesifikasi, s), &c.rekening, &c.kelompok))
        })
        .collect();
    if calon.is_empty() {
        return Ok(0);
    }
    let shs = DaftarShs::muat(conn, tahun_id)?;
    let mut n = 0;
    let mut ubah = conn.prepare("UPDATE rincian_item SET shs_id = ?2 WHERE id = ?1")?;
    for c in calon {
        let satuan = c.satuan.each_ref().map(String::as_str);
        // Yang sudah memakai SHS rencana hanya boleh naik ke SHS resmi
        let hanya_resmi = c.sumber.as_deref() == Some("rencana");
        if let Some(id) = shs.cari(&c.uraian, &c.spesifikasi, &satuan, c.harga, &c.rekening, hanya_resmi) {
            n += ubah.execute([c.id, id])?;
        }
    }
    Ok(n)
}

/// Cocokkan anggaran di tahun itu, kalau ada.
pub fn cocokkan_tahun(conn: &Connection, tahun_id: i64) -> rusqlite::Result<usize> {
    let anggaran: Vec<i64> = conn
        .prepare("SELECT id FROM anggaran WHERE tahun_anggaran_id = ?1")?
        .query_map([tahun_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    anggaran.into_iter().map(|id| cocokkan(conn, id)).sum()
}

// ── Selisih harga ────────────────────────────────────────────────────────────

/// Item yang harganya tidak sama dengan SHS yang dipakainya.
#[derive(Debug, Serialize)]
pub struct SelisihHarga {
    pub item_id: i64,
    pub anggaran_sub_kegiatan_id: i64,
    pub sub_kode: String,
    pub sub_uraian: String,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub harga_item: f64,
    pub harga_shs: f64,
    pub total_item: f64,
    pub total_shs: f64,
    pub realisasi: f64,
    pub shs_jenis: String,
    pub shs_sumber: String,
    pub shs_satuan: String,
    /// Satuan SHS tidak ada di koefisien item, jadi harganya belum tentu sebanding
    pub satuan_beda: bool,
}

pub fn get_selisih_harga(conn: &Connection, anggaran_id: i64) -> Result<Vec<SelisihHarga>, String> {
    let sql = format!(
        "SELECT ri.id, ask.id, msk.kode, {}, ri.uraian, ri.spesifikasi, ri.harga, s.harga,
                ri.volume * COALESCE(ri.koef2, 1.0) * COALESCE(ri.koef3, 1.0) * COALESCE(ri.koef4, 1.0)
                    * (1.0 + ri.ppn / 100.0),
                ri.realisasi, s.jenis, s.sumber, s.satuan,
                ri.satuan, COALESCE(ri.satuan2, ''), COALESCE(ri.satuan3, ''), COALESCE(ri.satuan4, '')
         FROM {ITEM_SAMPAI_SUB}
         JOIN master_sub_kegiatan msk ON msk.id = ask.master_sub_kegiatan_id
         JOIN shs s ON s.id = ri.shs_id
         WHERE ask.anggaran_id = ?1 AND ask.bebas_shs = 0 AND NOT ({REKENING_GAJI})
           AND ri.dikunci = 0 AND s.harga > 0 AND ABS(ri.harga - s.harga) >= 0.005
         ORDER BY msk.kode, rr.urutan, rr.id, rp.urutan, rp.id, rk.urutan, rk.id, ri.urutan, ri.id",
        uraian("master_sub_kegiatan", "msk", TAHUN_ANGGARAN)
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let hasil = stmt
        .query_map([anggaran_id], |r| {
            let (harga_item, harga_shs, pengali): (f64, f64, f64) = (r.get(6)?, r.get(7)?, r.get(8)?);
            let shs_satuan: String = r.get(12)?;
            let mut satuan_beda = true;
            for i in 13..17 {
                satuan_beda &= teks_kunci(&r.get::<_, String>(i)?) != teks_kunci(&shs_satuan);
            }
            Ok(SelisihHarga {
                item_id: r.get(0)?,
                anggaran_sub_kegiatan_id: r.get(1)?,
                sub_kode: r.get(2)?,
                sub_uraian: r.get(3)?,
                uraian: r.get(4)?,
                spesifikasi: r.get(5)?,
                harga_item,
                harga_shs,
                total_item: pengali * harga_item,
                total_shs: pengali * harga_shs,
                realisasi: r.get(9)?,
                shs_jenis: r.get(10)?,
                shs_sumber: r.get(11)?,
                shs_satuan,
                satuan_beda,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<_>>()
        .map_err(|e| e.to_string());
    hasil
}

/// Samakan harga item yang dipilih dengan SHS-nya. Isi sebelum dan sesudahnya direkam,
/// jadi bisa dikembalikan dari Riwayat Rekam.
pub fn terapkan_harga(conn: &Connection, anggaran_id: i64, item_ids: &[i64]) -> Result<usize, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let boleh: HashSet<i64> = get_selisih_harga(&tx, anggaran_id)?.iter().map(|s| s.item_id).collect();
    let pilihan: Vec<i64> = item_ids.iter().copied().filter(|id| boleh.contains(id)).collect();
    if pilihan.is_empty() {
        return Ok(0);
    }
    ruang_kerja::amankan(&tx, anggaran_id, "Sebelum menyesuaikan harga dengan SHS")?;
    let tanda = vec!["?"; pilihan.len()].join(",");
    let n = tx
        .execute(
            &format!(
                "UPDATE rincian_item SET harga = (SELECT s.harga FROM shs s WHERE s.id = shs_id) WHERE id IN ({tanda})"
            ),
            params_from_iter(&pilihan),
        )
        .map_err(|e| e.to_string())?;
    ruang_kerja::amankan(&tx, anggaran_id, &format!("Menyesuaikan harga {n} item dengan SHS"))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(n)
}

/// Hapus SHS. Item yang memakainya tetap ada dengan uraian dan harganya, lalu dicocokkan
/// lagi dengan SHS lain. Mengembalikan jumlah item yang memakainya.
pub fn hapus_shs(conn: &Connection, ids: &[i64]) -> Result<usize, String> {
    let hapus = || -> rusqlite::Result<usize> {
        let tx = conn.unchecked_transaction()?;
        let mut tahun = HashSet::new();
        let mut n = 0;
        for id in ids {
            tahun.insert(tx.query_row("SELECT tahun_anggaran_id FROM shs WHERE id = ?1", [id], |r| r.get::<_, i64>(0))?);
            n += tx.execute("UPDATE rincian_item SET shs_id = NULL WHERE shs_id = ?1", params![id])?;
            tx.execute("DELETE FROM shs WHERE id = ?1", [id])?;
        }
        if n > 0 {
            for id in tahun {
                cocokkan_tahun(&tx, id)?;
            }
        }
        tx.commit()?;
        Ok(n)
    };
    hapus().map_err(|e| e.to_string())
}


// ── Kode untuk pencarian di SIPD ─────────────────────────────────────────────

/// Kode sebuah SHS, untuk mencari barangnya saat menginput di SIPD.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct KodeShs {
    pub kode: String,
    pub kode_kelompok: Option<String>,
    pub uraian_kelompok: Option<String>,
    pub id_sipd: Option<String>,
    /// false = SHS rencana, yang kodenya dibuat sendiri dan tidak ada di SIPD
    pub resmi: bool,
    /// Kode SHS resmi lain yang uraian, spesifikasi, satuan, dan harganya sama. Bila ada,
    /// tautan otomatis tidak bisa memastikan mana yang dipakai di SIPD.
    pub kode_lain: Vec<String>,
}

/// Kode untuk SHS dengan id tersebut. SHS yang sudah dihapus tidak ikut.
///
/// Hanya membaca SHS yang diminta dan SHS yang harganya sama dengannya, bukan seluruh SHS.
pub fn kode_shs(conn: &Connection, ids: &HashSet<i64>) -> rusqlite::Result<HashMap<i64, KodeShs>> {
    type Kunci = (String, String, String);
    let sen = |harga: f64| (harga * 100.0).round() as i64;
    let mut satu = conn.prepare(
        "SELECT tahun_anggaran_id, uraian, COALESCE(spesifikasi, ''), satuan, harga, sumber = 'resmi',
                kode, NULLIF(kode_kelompok, ''), NULLIF(uraian_kelompok, ''), NULLIF(id_sipd, '')
         FROM shs WHERE id = ?1",
    )?;
    let mut seharga = conn.prepare(
        "SELECT uraian, COALESCE(spesifikasi, ''), satuan, harga, kode FROM shs
         WHERE tahun_anggaran_id = ?1 AND harga BETWEEN ?2 - 0.01 AND ?2 + 0.01 AND sumber = 'resmi' ORDER BY id",
    )?;
    // Kode SHS resmi per tahun dan harga, dikelompokkan menurut isinya
    let mut resmi_sama: HashMap<(i64, i64), HashMap<Kunci, Vec<String>>> = HashMap::new();
    let mut hasil = HashMap::new();
    for &id in ids {
        let mut baris = satu.query([id])?;
        let Some(r) = baris.next()? else { continue };
        let (tahun, harga): (i64, f64) = (r.get(0)?, r.get(4)?);
        let isi = kunci(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?);
        let mut k = KodeShs {
            resmi: r.get(5)?,
            kode: r.get(6)?,
            kode_kelompok: r.get(7)?,
            uraian_kelompok: r.get(8)?,
            id_sipd: r.get(9)?,
            kode_lain: Vec::new(),
        };
        if k.resmi {
            let kelompok = match resmi_sama.entry((tahun, sen(harga))) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let mut kelompok: HashMap<Kunci, Vec<String>> = HashMap::new();
                    let mut baris = seharga.query(params![tahun, harga])?;
                    while let Some(r) = baris.next()? {
                        if sen(r.get(3)?) != sen(harga) {
                            continue;
                        }
                        let isi = kunci(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?);
                        let daftar = kelompok.entry(isi).or_default();
                        let kode: String = r.get(4)?;
                        if !daftar.contains(&kode) {
                            daftar.push(kode);
                        }
                    }
                    e.insert(kelompok)
                }
            };
            k.kode_lain = kelompok.get(&isi).into_iter().flatten().filter(|x| **x != k.kode).cloned().collect();
        }
        hasil.insert(id, k);
    }
    Ok(hasil)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 1 gaji, 2 Pena, 3 Kertas (tertaut SHS rencana), 4 Honor dengan satuan di koefisien 2.
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2030, 1), (2, 2031, 0);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'Sub A');
            INSERT INTO rekening (id, kode, uraian, level) VALUES
                (1, '5.1.01.01.001.00001', 'Gaji Pokok', 6), (2, '5.1.02.01', 'Barang', 4);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 1000);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1), (2, 1, 2);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'g'), (2, 2, 'b');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'g'), (2, 2, 'b');
            INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, uraian, satuan, harga) VALUES
                (1, 1, 'SSH', 'rencana', 'R', 'Kertas', 'Rim', 50);
            INSERT INTO rincian_item (id, rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan, koef2, satuan2, harga) VALUES
                (1, 1, NULL, 'Gaji Pokok', NULL, 1, 'Tahun', NULL, NULL, 900),
                (2, 2, NULL, 'Pena', '-', 2, 'Buah', NULL, NULL, 10),
                (3, 2, 1, 'Kertas', NULL, 3, 'Rim', NULL, NULL, 50),
                (4, 2, NULL, 'Honor', 'Ahli', 2, 'Kali', 5, 'Orang / Hari', 100);
        ").unwrap();
        conn
    }

    fn shs(conn: &Connection, id: i64, uraian: &str, spek: &str, satuan: &str, harga: f64) {
        conn.execute(
            "INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga)
             VALUES (?1, 1, 'SBU', 'resmi', 'X', ?2, ?3, ?4, ?5)",
            params![id, uraian, spek, satuan, harga],
        ).unwrap();
    }

    fn tautan(conn: &Connection) -> Vec<Option<i64>> {
        conn.prepare("SELECT shs_id FROM rincian_item ORDER BY id").unwrap()
            .query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    #[test]
    fn kode_shs_menandai_kode_kembar_dan_shs_rencana() {
        let conn = db();
        conn.execute_batch("
            INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, kode_kelompok, uraian, spesifikasi, satuan, harga) VALUES
                (10, 1, 'resmi', '1.1.12.01.0001', '1.1.12.01', 'Pena', '-', 'Buah', 10),
                (11, 1, 'resmi', '1.1.12.02.0001', '1.1.12.02', 'pena', NULL, 'Buah', 10),
                (12, 1, 'resmi', '1.1.12.03.0001', '1.1.12.03', 'Pena', NULL, 'Buah', 15),
                (13, 2, 'resmi', '1.1.12.04.0001', '1.1.12.04', 'Pena', NULL, 'Buah', 10);
        ").unwrap();
        let k = kode_shs(&conn, &HashSet::from([1, 10, 12, 999])).unwrap();
        assert_eq!(k.len(), 3);
        assert_eq!(k[&10].kode, "1.1.12.01.0001");
        assert_eq!(k[&10].kode_kelompok.as_deref(), Some("1.1.12.01"));
        assert_eq!(k[&10].kode_lain, ["1.1.12.02.0001"]);
        assert!(k[&12].kode_lain.is_empty());
        assert!(!k[&1].resmi);
    }

    #[test]
    fn item_lama_terhubung_saat_shs_masuk_tanpa_mengubah_harga() {
        let conn = db();
        assert_eq!(cocokkan(&conn, 1).unwrap(), 0);
        shs(&conn, 10, "PENA", "", "buah", 10.0);
        shs(&conn, 11, "Kertas", "-", "Rim", 60.0);
        shs(&conn, 12, "Honor", "ahli", "Orang/Hari", 80.0);
        shs(&conn, 13, "Gaji Pokok", "", "Tahun", 900.0);
        assert_eq!(cocokkan_tahun(&conn, 1).unwrap(), 3);
        assert_eq!(tautan(&conn), [None, Some(10), Some(11), Some(12)]);
        let total: f64 = conn.query_row("SELECT SUM(harga) FROM rincian_item", [], |r| r.get(0)).unwrap();
        assert_eq!(total, 1060.0);
        // Yang sudah terhubung ke SHS resmi tidak dipindah lagi
        shs(&conn, 14, "Pena", "", "Buah", 10.0);
        assert_eq!(cocokkan(&conn, 1).unwrap(), 0);
        assert_eq!(cocokkan_tahun(&conn, 2).unwrap(), 0);
    }

    #[test]
    fn yang_meragukan_tidak_ditebak() {
        let conn = db();
        shs(&conn, 10, "Pena", "", "Buah", 11.0);
        shs(&conn, 11, "Pena", "", "Buah", 12.0);
        shs(&conn, 12, "Pena", "Biru", "Buah", 10.0);
        shs(&conn, 13, "Honor", "Ahli", "Orang / Hari", 0.0);
        assert_eq!(cocokkan(&conn, 1).unwrap(), 0);
        // Rekening yang sama menentukan pilihannya
        conn.execute("INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (11, '5.1.02.01')", []).unwrap();
        assert_eq!(cocokkan(&conn, 1).unwrap(), 1);
        assert_eq!(tautan(&conn)[1], Some(11));
    }

    #[test]
    fn harga_diterapkan_hanya_untuk_yang_dipilih_dan_bisa_dikembalikan() {
        let conn = db();
        shs(&conn, 10, "Pena", "", "Buah", 15.0);
        shs(&conn, 12, "Honor", "Ahli", "Orang / Hari", 80.0);
        cocokkan(&conn, 1).unwrap();
        let s = get_selisih_harga(&conn, 1).unwrap();
        let ringkas: Vec<_> = s.iter().map(|s| (s.item_id, s.total_item, s.total_shs, s.satuan_beda)).collect();
        assert_eq!(ringkas, [(2, 20.0, 30.0, false), (4, 1000.0, 800.0, false)]);

        // Item 3 tidak punya selisih, jadi diabaikan
        assert_eq!(terapkan_harga(&conn, 1, &[2, 3]).unwrap(), 1);
        let sisa: Vec<i64> = get_selisih_harga(&conn, 1).unwrap().iter().map(|s| s.item_id).collect();
        assert_eq!(sisa, [4]);
        let rekam = ruang_kerja::get_rekam(&conn, 1).unwrap();
        assert_eq!(rekam.len(), 2);
        ruang_kerja::pulihkan_rekam(&conn, rekam[1].id).unwrap();
        assert_eq!(get_selisih_harga(&conn, 1).unwrap().len(), 2);

        conn.execute("UPDATE rincian_item SET satuan2 = 'Paket' WHERE id = 4", []).unwrap();
        assert!(get_selisih_harga(&conn, 1).unwrap()[1].satuan_beda);
    }

    #[test]
    fn menghapus_shs_tidak_menghapus_item() {
        let conn = db();
        shs(&conn, 10, "Pena", "", "Buah", 10.0);
        cocokkan(&conn, 1).unwrap();
        shs(&conn, 11, "Pena", "", "Buah", 10.0);
        assert_eq!(hapus_shs(&conn, &[10]).unwrap(), 1);
        assert_eq!(tautan(&conn)[1], Some(11));
        assert_eq!(hapus_shs(&conn, &[11]).unwrap(), 1);
        assert_eq!(tautan(&conn)[1], None);
    }

    #[test]
    fn berpindah_ke_isi_lama_ikut_mencocokkan() {
        let conn = db();
        ruang_kerja::buat_uji_coba(&conn, 1, "Coba", None).unwrap();
        shs(&conn, 10, "Pena", "", "Buah", 10.0);
        cocokkan(&conn, 1).unwrap();
        ruang_kerja::pindah_uji_coba(&conn, 1, None).unwrap();
        assert_eq!(tautan(&conn)[1], Some(10));
    }
}
