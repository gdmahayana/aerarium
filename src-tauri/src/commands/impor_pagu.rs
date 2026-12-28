//! Impor sub kegiatan beserta pagunya ke satu anggaran dari CSV berkepala
//! `kode`, `pagu`, dan opsional `target`. Kolom lain diabaikan.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::nama_tahun::{isian_sub, TAHUN_ANGGARAN};
use super::nomenklatur::{baca_teks, kunci_kode, pembaca_csv, rapikan, Perbedaan};

#[derive(Debug)]
struct Baris {
    kode: String,
    pagu: f64,
    target: String,
}

#[derive(Debug, Default, Serialize)]
pub struct HasilImporPagu {
    pub baru: usize,
    pub sama: usize,
    pub total_file: f64,
    pub perbedaan: Vec<Perbedaan>,
    /// Kode yang sudah ada di anggaran tetapi tidak ada di file. Dibiarkan apa adanya.
    pub di_luar_file: Vec<String>,
}

/// Hitung akibat impor tanpa mengubah database.
pub fn periksa(conn: &Connection, anggaran_id: i64, path: &str) -> Result<HasilImporPagu, String> {
    let baris = baca_csv(&baca_teks(path)?)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    terapkan(&tx, anggaran_id, &baris, false)
}

/// Pagu dan target yang sudah terisi hanya diganti bila `timpa` true.
pub fn impor(conn: &Connection, anggaran_id: i64, path: &str, timpa: bool) -> Result<HasilImporPagu, String> {
    let baris = baca_csv(&baca_teks(path)?)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let hasil = terapkan(&tx, anggaran_id, &baris, timpa)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

fn baca_csv(teks: &str) -> Result<Vec<Baris>, String> {
    let mut kolom: Option<(usize, usize, Option<usize>)> = None;
    let mut hasil: Vec<Baris> = Vec::new();
    for rekaman in pembaca_csv(teks).records() {
        let rekaman = rekaman.map_err(|e| format!("CSV tidak bisa dibaca: {e}"))?;
        let nomor = rekaman.position().map_or(0, |p| p.line());
        let Some((i_kode, i_pagu, i_target)) = kolom else {
            let cari = |nama: &str| rekaman.iter().position(|s| rapikan(s).eq_ignore_ascii_case(nama));
            if let (Some(k), Some(p)) = (cari("kode"), cari("pagu")) {
                kolom = Some((k, p, cari("target")));
            }
            continue;
        };
        let sel = |i: usize| rapikan(rekaman.get(i).unwrap_or(""));
        let kode = sel(i_kode);
        if kode.is_empty() {
            continue;
        }
        let pagu = baca_rupiah(&sel(i_pagu))
            .ok_or_else(|| format!("Pagu di baris {nomor} tidak dikenali: \"{}\"", sel(i_pagu)))?;
        if hasil.iter().any(|b| kunci_kode(&b.kode) == kunci_kode(&kode)) {
            return Err(format!("Kode {kode} muncul lebih dari sekali (baris {nomor})"));
        }
        hasil.push(Baris { kode, pagu, target: i_target.map(sel).unwrap_or_default() });
    }
    if kolom.is_none() {
        return Err("File harus punya kepala kolom \"kode\" dan \"pagu\"".into());
    }
    if hasil.is_empty() {
        return Err("Tidak ada sub kegiatan di file ini".into());
    }
    Ok(hasil)
}

/// Terima `1234567`, `1.234.567`, dan `1.234.567,00`. Bentuk lain ditolak supaya
/// angka tidak salah dibaca diam-diam.
pub(super) fn baca_rupiah(s: &str) -> Option<f64> {
    let s = s.strip_prefix("Rp").unwrap_or(s).trim();
    let (bulat, sen) = s.split_once(',').unwrap_or((s, "0"));
    let angka = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let bagian: Vec<&str> = bulat.split('.').collect();
    let ribuan_benar = bagian.len() == 1 || (bagian[0].len() <= 3 && bagian[1..].iter().all(|b| b.len() == 3));
    if !bagian.iter().all(|b| angka(b)) || !ribuan_benar || !angka(sen) || sen.len() > 2 {
        return None;
    }
    format!("{}.{sen}", bagian.concat()).parse().ok()
}

fn terapkan(conn: &Connection, anggaran_id: i64, baris: &[Baris], timpa: bool) -> Result<HasilImporPagu, String> {
    let katalog = conn
        .prepare(&format!("SELECT id, kode, {}, {} FROM master_sub_kegiatan m WHERE aktif = 1
                  ORDER BY EXISTS (SELECT 1 FROM anggaran_sub_kegiatan a
                                   WHERE a.anggaran_id = ?1 AND a.master_sub_kegiatan_id = m.id) DESC, id",
                 isian_sub("m", "indikator", TAHUN_ANGGARAN), isian_sub("m", "satuan", TAHUN_ANGGARAN)))
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok((
                r.get::<_, i64>(0)?, kunci_kode(&r.get::<_, String>(1)?),
                r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?,
            )))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| e.to_string())?;
    let cari = |kode: &str| katalog.iter().find(|k| k.1 == kunci_kode(kode));

    let asing: Vec<&str> = baris.iter().map(|b| b.kode.as_str()).filter(|k| cari(k).is_none()).collect();
    if !asing.is_empty() {
        return Err(format!(
            "{} kode tidak ada atau nonaktif di Master Data: {}. Impor nomenklatur dulu di Master Data.",
            asing.len(), asing.join(", ")
        ));
    }

    let mut hasil = HasilImporPagu { total_file: baris.iter().map(|b| b.pagu).sum(), ..Default::default() };
    let simpan = |sql: &str, p: &[&dyn rusqlite::ToSql]| conn.execute(sql, p).map_err(|e| e.to_string());
    for b in baris {
        let Some((msk_id, _, indikator, satuan)) = cari(&b.kode) else { continue };
        let target = match b.target.parse::<f64>() {
            Ok(_) => format!("{} {}", b.target, satuan.as_deref().unwrap_or("")).trim().to_string(),
            Err(_) => b.target.clone(),
        };
        let lama: Option<(i64, f64, String)> = conn
            .query_row(
                "SELECT id, pagu, COALESCE(target_keluaran, '') FROM anggaran_sub_kegiatan
                 WHERE anggaran_id = ?1 AND master_sub_kegiatan_id = ?2",
                [anggaran_id, *msk_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((id, pagu_lama, target_lama)) = lama else {
            simpan(
                "INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu, keluaran, target_keluaran)
                 VALUES (?1, ?2, ?3, ?4, NULLIF(?5, ''))",
                params![anggaran_id, msk_id, b.pagu, indikator, target],
            )?;
            hasil.baru += 1;
            continue;
        };

        let jumlah_awal = hasil.perbedaan.len();
        if (pagu_lama - b.pagu).abs() >= 0.005 {
            hasil.perbedaan.push(Perbedaan {
                kode: b.kode.clone(), kolom: "pagu".into(), lama: pagu_lama.to_string(), baru: b.pagu.to_string(),
            });
            if timpa {
                simpan("UPDATE anggaran_sub_kegiatan SET pagu = ?1 WHERE id = ?2", params![b.pagu, id])?;
            }
        }
        if !target.is_empty() && target != target_lama {
            if !target_lama.is_empty() {
                hasil.perbedaan.push(Perbedaan {
                    kode: b.kode.clone(), kolom: "target".into(), lama: target_lama.clone(), baru: target.clone(),
                });
            }
            if timpa || target_lama.is_empty() {
                simpan("UPDATE anggaran_sub_kegiatan SET target_keluaran = ?1 WHERE id = ?2", params![target, id])?;
            }
        }
        if hasil.perbedaan.len() == jumlah_awal {
            hasil.sama += 1;
        }
    }

    let di_anggaran: Vec<String> = conn
        .prepare("SELECT m.kode FROM anggaran_sub_kegiatan a JOIN master_sub_kegiatan m
                  ON m.id = a.master_sub_kegiatan_id WHERE a.anggaran_id = ?1 ORDER BY m.kode")
        .and_then(|mut s| s.query_map([anggaran_id], |r| r.get(0))?.collect())
        .map_err(|e| e.to_string())?;
    hasil.di_luar_file = di_anggaran
        .into_iter()
        .filter(|k| !baris.iter().any(|b| kunci_kode(&b.kode) == kunci_kode(k)))
        .collect();
    Ok(hasil)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "kode,uraian,pagu,target,satuan\n1.01.01.2.01.0001,A,1000,3,Dokumen\n1.01.01.2.01.0002,B,\"2.500.000,50\",,\n";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030), (2, 2031);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1), (2, 2);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '1.01.01', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '1.01.01.2.01', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian, indikator, satuan) VALUES
                (1, 1, '1.01.01.2.01.01', 'A', 'Jumlah A', 'Dokumen'), (2, 1, '1.01.01.2.01.0002', 'B', NULL, NULL),
                (3, 1, '1.01.01.2.01.0003', 'C', NULL, NULL);
        ").unwrap();
        conn
    }

    fn jalankan(conn: &Connection, csv: &str, timpa: bool) -> Result<HasilImporPagu, String> {
        terapkan(conn, 1, &baca_csv(csv)?, timpa)
    }

    fn isi(conn: &Connection, msk: i64) -> (f64, Option<String>, Option<String>) {
        conn.query_row(
            "SELECT pagu, keluaran, target_keluaran FROM anggaran_sub_kegiatan WHERE anggaran_id = 1 AND master_sub_kegiatan_id = ?1",
            [msk], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap()
    }

    #[test]
    fn sub_kegiatan_baru_masuk_dengan_pagu_indikator_dan_target() {
        let conn = db();
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.baru, h.total_file), (2, 2_501_000.5));
        assert_eq!(isi(&conn, 1), (1000.0, Some("Jumlah A".into()), Some("3 Dokumen".into())));
        assert_eq!(isi(&conn, 2), (2_500_000.5, None, None));
        let lain: i64 = conn.query_row("SELECT COUNT(*) FROM anggaran_sub_kegiatan WHERE anggaran_id = 2", [], |r| r.get(0)).unwrap();
        assert_eq!(lain, 0);
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.baru, h.sama), (0, 2));
    }

    #[test]
    fn pagu_yang_berbeda_hanya_diganti_bila_diminta() {
        let conn = db();
        conn.execute_batch("INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 7), (1, 3, 9);").unwrap();
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.baru, h.perbedaan.len()), (1, 1));
        assert_eq!(h.di_luar_file, ["1.01.01.2.01.0003"]);
        // Target yang tadinya kosong tetap dilengkapi
        assert_eq!((isi(&conn, 1).0, isi(&conn, 1).2), (7.0, Some("3 Dokumen".into())));
        jalankan(&conn, CSV, true).unwrap();
        assert_eq!((isi(&conn, 1).0, isi(&conn, 3).0), (1000.0, 9.0));
    }

    #[test]
    fn kode_asing_membatalkan_impor() {
        let conn = db();
        let pesan = jalankan(&conn, "kode;pagu\n1.01.01.2.01.0001;5\n9.99.99.2.01.0001;5\n", false).unwrap_err();
        assert!(pesan.contains("9.99.99.2.01.0001"), "{pesan}");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM anggaran_sub_kegiatan", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn rupiah_yang_meragukan_ditolak() {
        assert_eq!(baca_rupiah("Rp 1.234.567"), Some(1_234_567.0));
        for s in ["", "1,234,567", "1.5", "12.34.567", "-5", "abc", "1000.00"] {
            assert_eq!(baca_rupiah(s), None, "{s}");
        }
        assert!(baca_csv("a,b\n1,2\n").is_err());
        assert!(baca_csv("kode,pagu\n1.1,5\n1.01,6\n").is_err());
    }
}
