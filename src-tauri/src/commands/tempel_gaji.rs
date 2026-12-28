//! Isi rincian gaji dan TPP, satu nominal setahun per rekening. Nominalnya berasal dari
//! hitungan yang diketik (rumusnya di `src/lib/gaji.ts`) atau dari tabel Excel yang ditempel.
//! Yang disimpan hanya jumlah per rekening, tanpa data pegawai.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::ancer_ancer::baca_nominal;
use super::nama_tahun::{self, uraian, TAHUN_ANGGARAN};
use super::nomenklatur::rapikan;
use super::rekening::nama_bawaan;
use super::tautan_shs::{rekening_gaji, REKENING_GAJI};
use super::{rekening, rincian, ruang_kerja};
use crate::models::rincian::TambahRincianItemInput;

type Hasil<T> = Result<T, String>;

fn e(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug, Serialize)]
pub struct Kolom {
    pub judul: String,
    pub total: f64,
    /// Nominal tiap baris, urutannya sama dengan `Tempelan::baris`
    pub nilai: Vec<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct BarisTempelan {
    pub kode: String,
    pub uraian: String,
}

#[derive(Debug, Serialize)]
pub struct Tempelan {
    pub baris: Vec<BarisTempelan>,
    pub kolom: Vec<Kolom>,
}

/// Format akuntansi Excel menampilkan nol sebagai "-"
fn nominal_sel(s: &str) -> Option<f64> {
    if s == "-" { Some(0.0) } else { baca_nominal(s) }
}

/// Baca tabel yang disalin dari Excel. Yang diambil hanya baris rekening gaji sampai sub rincian
/// objek; baris jumlah dan judul dilewati. Semua kolom angka dikembalikan supaya bisa dipilih.
pub fn baca_tempelan(teks: &str) -> Hasil<Tempelan> {
    let mut judul: Vec<String> = Vec::new();
    let mut baris = Vec::new();
    let mut isi: Vec<Vec<String>> = Vec::new();
    let mut pernah = HashSet::new();
    let mut pembaca =
        csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(b'\t').from_reader(teks.as_bytes());
    for rekaman in pembaca.records() {
        let rekaman = rekaman.map_err(|g| format!("Tempelan tidak bisa dibaca: {g}"))?;
        let sel: Vec<String> = rekaman.iter().map(rapikan).collect();
        let Some(i) = sel.iter().position(|s| rekening_gaji(s) && s.split('.').count() == 6) else {
            if baris.is_empty() && sel.iter().any(|s| s.to_lowercase().contains("rekening")) {
                judul = sel;
            }
            continue;
        };
        let kode = sel[i].clone();
        if !pernah.insert(kode.clone()) {
            return Err(format!("Rekening {kode} muncul lebih dari sekali di tempelan"));
        }
        let uraian = sel[i + 1..].iter().find(|s| !s.is_empty() && nominal_sel(s).is_none()).cloned();
        baris.push(BarisTempelan { uraian: uraian.or(nama_bawaan(&kode).map(String::from)).unwrap_or_default(), kode });
        // Kolom kode bukan nominal
        isi.push(sel.into_iter().enumerate().map(|(k, s)| if k == i { String::new() } else { s }).collect());
    }
    if baris.is_empty() {
        return Err("Tidak ada baris rekening gaji (5.1.01.01 atau 5.1.01.02) di tempelan. Salin tabelnya beserta kolom kode rekening.".into());
    }
    let lebar = isi.iter().map(Vec::len).max().unwrap_or(0);
    let kolom: Vec<Kolom> = (0..lebar)
        .map(|k| {
            let nilai: Vec<Option<f64>> = isi.iter().map(|b| b.get(k).and_then(|s| nominal_sel(s))).collect();
            Kolom {
                judul: judul.get(k).filter(|j| !j.is_empty()).cloned().unwrap_or_else(|| format!("Kolom {}", k + 1)),
                total: nilai.iter().flatten().sum(),
                nilai,
            }
        })
        .filter(|k| k.nilai.iter().flatten().any(|n| *n != 0.0))
        .collect();
    if kolom.is_empty() {
        return Err("Tidak ada nominal di tempelan".into());
    }
    Ok(Tempelan { baris, kolom })
}

#[derive(Debug, Deserialize, Clone)]
pub struct NominalGaji {
    pub kode: String,
    pub uraian: String,
    pub nominal: f64,
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Tindakan {
    Ubah,
    Tambah,
    Sama,
    Lewati,
}

#[derive(Debug, Serialize)]
pub struct BarisGaji {
    pub kode: String,
    pub uraian: String,
    pub sekarang: f64,
    pub baru: f64,
    pub tindakan: Tindakan,
    /// Alasan dilewati, atau yang perlu dilengkapi sesudahnya
    pub catatan: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HasilGaji {
    pub uji_coba: Option<String>,
    pub baris: Vec<BarisGaji>,
    /// Rekening gaji di sub kegiatan ini yang tidak ada di tempelan. Dibiarkan.
    pub di_luar_tempelan: Vec<BarisGaji>,
    pub total_sekarang: f64,
    pub total_sesudah: f64,
}

/// Hitung akibatnya tanpa mengubah rincian.
pub fn periksa(conn: &Connection, ask_id: i64, nominal: &[NominalGaji]) -> Hasil<HasilGaji> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    // tx tidak di-commit, jadi semuanya dibatalkan saat keluar dari fungsi
    isi_rincian(&tx, ask_id, nominal)
}

/// Isi sebelum dan sesudahnya direkam, jadi selalu bisa dibatalkan dari Rekam & Uji Coba.
pub fn terapkan(conn: &Connection, ask_id: i64, nominal: &[NominalGaji]) -> Hasil<HasilGaji> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let anggaran_id = anggaran(&tx, ask_id)?;
    ruang_kerja::amankan(&tx, anggaran_id, "Sebelum mengisi nominal gaji")?;
    let hasil = isi_rincian(&tx, ask_id, nominal)?;
    ruang_kerja::amankan(&tx, anggaran_id, "Isi nominal gaji")?;
    tx.commit().map_err(e)?;
    Ok(hasil)
}

#[derive(Debug, Serialize)]
pub struct SubGaji {
    pub id: i64,
    pub kode: String,
    pub uraian: String,
    pub pagu: f64,
}

#[derive(Debug, Serialize)]
pub struct RekeningGaji {
    pub kode: String,
    pub uraian: String,
    /// Ada di rincian belanja anggaran ini. Selama rincian gajinya masih kosong, yang ditandai
    /// adalah rekening di katalog bawaan, supaya tahun baru tetap bisa dihitung.
    pub dipakai: bool,
}

#[derive(Debug, Serialize)]
pub struct HitunganGaji {
    /// Semua rekening gaji sampai sub rincian objek di Master Data. Impor SHS ikut mengisi Master
    /// Data, jadi isinya bisa memuat rekening yang tidak dipakai di anggaran ini.
    pub rekening: Vec<RekeningGaji>,
    /// Sub kegiatan yang memuat rekening gaji, atau namanya menyebut gaji
    pub sub: Vec<SubGaji>,
    pub isi: Option<serde_json::Value>,
}

/// Hitungan berlaku untuk satu anggaran, jadi kode sub kegiatannya kosong. Isian lama yang
/// tersimpan per sub kegiatan tetap terbaca sampai hitungannya disimpan lagi.
pub fn get_hitungan(conn: &Connection, anggaran_id: i64) -> Hasil<HitunganGaji> {
    let mut rekening = conn
        .prepare(&format!(
            "SELECT r.kode, {},
                EXISTS (SELECT 1 FROM rincian_rekening rr JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
                        WHERE rr.rekening_id = r.id AND ask.anggaran_id = ?1)
             FROM rekening r WHERE {REKENING_GAJI} ORDER BY r.kode",
            uraian("rekening", "r", TAHUN_ANGGARAN)
        ))
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok(RekeningGaji { kode: r.get(0)?, uraian: r.get(1)?, dipakai: r.get(2)? }))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(e)?;
    rekening.retain(|r| r.kode.split('.').count() == 6);
    if !rekening.iter().any(|r| r.dipakai) {
        for r in &mut rekening {
            r.dipakai = nama_bawaan(&r.kode).is_some();
        }
    }
    let sub = conn
        .prepare(&format!(
            "SELECT * FROM (
                SELECT ask.id, m.kode, {} AS uraian, ask.pagu,
                    EXISTS (SELECT 1 FROM rincian_rekening rr JOIN rekening r ON r.id = rr.rekening_id
                            WHERE rr.anggaran_sub_kegiatan_id = ask.id AND {REKENING_GAJI}) AS berisi
                FROM anggaran_sub_kegiatan ask JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
                WHERE ask.anggaran_id = ?1)
             WHERE berisi OR uraian LIKE '%gaji%' ORDER BY berisi DESC, kode",
            uraian("master_sub_kegiatan", "m", TAHUN_ANGGARAN)
        ))
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok(SubGaji { id: r.get(0)?, kode: r.get(1)?, uraian: r.get(2)?, pagu: r.get(3)? }))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(e)?;
    let isi: Option<String> = conn
        .query_row(
            "SELECT isi_json FROM hitungan_gaji WHERE anggaran_id = ?1 ORDER BY kode_sub_kegiatan LIMIT 1",
            [anggaran_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(e)?;
    Ok(HitunganGaji {
        rekening,
        sub,
        isi: isi.map(|j| serde_json::from_str(&j)).transpose().map_err(e)?,
    })
}

pub fn simpan_hitungan(conn: &Connection, anggaran_id: i64, isi: &serde_json::Value) -> Hasil<()> {
    conn.execute(
        "INSERT INTO hitungan_gaji (anggaran_id, kode_sub_kegiatan, isi_json) VALUES (?1, '', ?2)
         ON CONFLICT (anggaran_id, kode_sub_kegiatan) DO UPDATE SET isi_json = excluded.isi_json",
        params![anggaran_id, isi.to_string()],
    )
    .map_err(e)?;
    Ok(())
}

fn anggaran(conn: &Connection, ask_id: i64) -> Hasil<i64> {
    conn.query_row("SELECT anggaran_id FROM anggaran_sub_kegiatan WHERE id = ?1", [ask_id], |r| r.get(0)).map_err(e)
}

struct ItemAda {
    id: i64,
    /// Perkalian koefisien dan PPN; nominal = harga x faktor
    faktor: f64,
    harga: f64,
    realisasi: f64,
    dikunci: bool,
}

fn isi_rincian(conn: &Connection, ask_id: i64, nominal: &[NominalGaji]) -> Hasil<HasilGaji> {
    let anggaran_id = anggaran(conn, ask_id)?;
    let ada = rekening_ada(conn, ask_id)?;
    let mut baris = Vec::new();
    for n in nominal {
        if !rekening_gaji(&n.kode) || !n.nominal.is_finite() || n.nominal < 0.0 {
            return Err(format!("Nominal untuk {} tidak bisa dipakai", n.kode));
        }
        let item = ada.get(&n.kode).map(|r| r.1.as_slice()).unwrap_or_default();
        let sekarang = jumlah(item);
        let (tindakan, catatan) = match item {
            _ if (sekarang - n.nominal).abs() < 0.5 => (Tindakan::Sama, None),
            [] => {
                let berdana = tambah(conn, ask_id, n)?;
                (Tindakan::Tambah, (!berdana).then(|| "Sumber dananya belum diisi".to_string()))
            }
            [i] => match harga_baru(i, n.nominal) {
                Ok(harga) => {
                    conn.execute("UPDATE rincian_item SET harga = ?1 WHERE id = ?2", params![harga, i.id]).map_err(e)?;
                    (Tindakan::Ubah, None)
                }
                Err(alasan) => (Tindakan::Lewati, Some(alasan)),
            },
            _ => (Tindakan::Lewati, Some(format!("Berisi {} item, jadi ubah sendiri di rinciannya", item.len()))),
        };
        baris.push(BarisGaji { kode: n.kode.clone(), uraian: n.uraian.clone(), sekarang, baru: n.nominal, tindakan, catatan });
    }
    let mut di_luar_tempelan: Vec<BarisGaji> = ada
        .iter()
        .filter(|(kode, _)| rekening_gaji(kode) && !nominal.iter().any(|n| n.kode == **kode))
        .map(|(kode, (uraian, item))| BarisGaji {
            kode: kode.clone(), uraian: uraian.clone(), sekarang: jumlah(item), baru: jumlah(item),
            tindakan: Tindakan::Sama, catatan: None,
        })
        .collect();
    di_luar_tempelan.sort_by(|a, b| a.kode.cmp(&b.kode));
    Ok(HasilGaji {
        uji_coba: ruang_kerja::get_uji_coba_aktif(conn, anggaran_id)?.map(|u| u.nama),
        total_sekarang: ada.values().map(|r| jumlah(&r.1)).sum(),
        total_sesudah: rekening_ada(conn, ask_id)?.values().map(|r| jumlah(&r.1)).sum(),
        baris, di_luar_tempelan,
    })
}

fn jumlah(item: &[ItemAda]) -> f64 {
    item.iter().map(|i| i.harga * i.faktor).sum()
}

/// Koefisien dibiarkan, jadi harganya harus tepat menghasilkan nominal itu.
fn harga_baru(i: &ItemAda, nominal: f64) -> Hasil<f64> {
    if i.dikunci {
        return Err("Itemnya terkunci".into());
    }
    if nominal + 0.5 < i.realisasi {
        return Err("Lebih kecil dari realisasinya".into());
    }
    let harga = (nominal / i.faktor * 100.0).round() / 100.0;
    if !harga.is_finite() || (harga * i.faktor - nominal).abs() > 0.005 {
        return Err("Tidak habis dibagi koefisien atau pajaknya, jadi ubah sendiri di rinciannya".into());
    }
    Ok(harga)
}

type RekeningAda = HashMap<String, (String, Vec<ItemAda>)>;

fn rekening_ada(conn: &Connection, ask_id: i64) -> Hasil<RekeningAda> {
    let mut hasil = RekeningAda::new();
    let mut stmt = conn
        .prepare(
            &format!("SELECT r.kode, {}, i.id,
                    i.volume * COALESCE(i.koef2, 1) * COALESCE(i.koef3, 1) * COALESCE(i.koef4, 1) * (1 + i.ppn / 100.0),
                    i.harga, i.realisasi, i.dikunci
             FROM rincian_rekening rr
             JOIN rekening r ON r.id = rr.rekening_id
             LEFT JOIN rincian_pengelompokan p ON p.rincian_rekening_id = rr.id
             LEFT JOIN rincian_keterangan k ON k.rincian_pengelompokan_id = p.id
             LEFT JOIN rincian_item i ON i.rincian_keterangan_id = k.id
             WHERE rr.anggaran_sub_kegiatan_id = ?1", uraian("rekening", "r", "?2")),
        )
        .map_err(e)?;
    let mut rows = stmt.query([ask_id, nama_tahun::dari_sub(conn, ask_id).map_err(e)?]).map_err(e)?;
    while let Some(r) = rows.next().map_err(e)? {
        let isi = hasil.entry(r.get(0).map_err(e)?).or_insert((r.get(1).map_err(e)?, Vec::new()));
        if let Some(id) = r.get(2).map_err(e)? {
            isi.1.push(ItemAda {
                id,
                faktor: r.get(3).map_err(e)?,
                harga: r.get(4).map_err(e)?,
                realisasi: r.get(5).map_err(e)?,
                dikunci: r.get(6).map_err(e)?,
            });
        }
    }
    Ok(hasil)
}

/// Rekening yang belum berisi mendapat satu item "1 Tahun x nominal", susunan yang sama dengan
/// ekspor gaji SIPD. Sumber dana mengikuti kelompok gaji lain di sub kegiatan ini.
/// Mengembalikan apakah sumber dananya terisi.
fn tambah(conn: &Connection, ask_id: i64, n: &NominalGaji) -> Hasil<bool> {
    let contoh: Vec<(String, String, Option<i64>)> = conn
        .prepare(
            "SELECT r.kode, p.jenis, p.sumber_dana_id FROM rincian_pengelompokan p
             JOIN rincian_rekening rr ON rr.id = p.rincian_rekening_id JOIN rekening r ON r.id = rr.rekening_id
             WHERE rr.anggaran_sub_kegiatan_id = ?1 ORDER BY p.sumber_dana_id IS NULL, p.id DESC",
        )
        .and_then(|mut s| s.query_map([ask_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
        .map_err(e)?;
    let (jenis, dana) = contoh
        .into_iter()
        .find(|c| rekening_gaji(&c.0))
        .map(|c| (c.1, c.2))
        .unwrap_or_else(|| ("pemaketan".into(), None));

    let (rekening_id, ..) = rekening::simpan(conn, &n.kode, &n.uraian).map_err(e)?;
    let nama: String = conn
        .query_row(
            &format!("SELECT {} FROM rekening r WHERE r.id = ?1", uraian("rekening", "r", "?2")),
            [rekening_id, nama_tahun::dari_sub(conn, ask_id).map_err(e)?], |r| r.get(0),
        )
        .map_err(e)?;
    // Rekeningnya bisa sudah ada tetapi belum berisi item
    conn.execute(
        "INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id, urutan)
         SELECT ?1, ?2, COALESCE((SELECT MAX(urutan) + 1 FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1), 0)
         WHERE NOT EXISTS (SELECT 1 FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1 AND rekening_id = ?2)",
        params![ask_id, rekening_id],
    ).map_err(e)?;
    let rr_id: i64 = conn.query_row(
        "SELECT id FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1 AND rekening_id = ?2 ORDER BY id LIMIT 1",
        params![ask_id, rekening_id], |r| r.get(0),
    ).map_err(e)?;
    conn.execute(
        "INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, jenis, sumber_dana_id) VALUES (?1, ?2, ?3, ?4)",
        params![rr_id, nama, jenis, dana],
    ).map_err(e)?;
    let rp_id = conn.last_insert_rowid();
    conn.execute("INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label) VALUES (?1, ?2)", params![rp_id, nama]).map_err(e)?;
    rincian::tambah_rincian_item(conn, TambahRincianItemInput {
        rincian_keterangan_id: conn.last_insert_rowid(),
        shs_id: None, uraian: nama, spesifikasi: None, volume: 1.0, satuan: "Tahun".into(),
        koef2: None, satuan2: None, koef3: None, satuan3: None, koef4: None, satuan4: None,
        harga: n.nominal, ppn: None, urutan: None,
    })?;
    Ok(dana.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "5.1.01.01.001.00001";
    const B: &str = "5.1.01.01.002.00001";
    const C: &str = "5.1.01.02.001.00001";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'S', 'S');
            INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'D', 'Dana');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '{A}', 'Gaji A', 6), (902, '{B}', 'Tunjangan B', 6);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 0);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901), (2, 1, 902);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, jenis, sumber_dana_id) VALUES (1, 1, 'x', 'pemaketan', 1), (2, 2, 'x', 'pemaketan', 1);
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'x');
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga) VALUES
                (1, 1, 'Gaji A', 'Tahun', 1, 1000), (2, 2, 'Tunjangan B', 'Bulan', 12, 100);
        ")).unwrap();
        conn
    }

    fn n(kode: &str, nominal: f64) -> NominalGaji {
        NominalGaji { kode: kode.into(), uraian: "Nama".into(), nominal }
    }

    fn tindakan(h: &HasilGaji) -> Vec<Tindakan> {
        h.baris.iter().map(|b| b.tindakan).collect()
    }

    #[test]
    fn tempelan_excel_dibaca_per_kolom() {
        let teks = format!(
            "Judul\n\nKode rekening\tUraian\tSekali bayar\tRencana\n5.1.01.01\tGaji dan tunjangan\t\t3.000\n\
             {A}\tGaji A\t100\t1.400\n{B}\tTunjangan B\tlihat hitungan\tRp 1.600,00\n{C}\tTPP\t -   \t-\n\tJUMLAH\t\t3.000\n"
        );
        let t = baca_tempelan(&teks).unwrap();
        assert_eq!(t.baris.iter().map(|b| (b.kode.as_str(), b.uraian.as_str())).collect::<Vec<_>>(), [(A, "Gaji A"), (B, "Tunjangan B"), (C, "TPP")]);
        assert_eq!(t.kolom.iter().map(|k| (k.judul.as_str(), k.total)).collect::<Vec<_>>(), [("Sekali bayar", 100.0), ("Rencana", 3000.0)]);
        assert_eq!(t.kolom[0].nilai, [Some(100.0), None, Some(0.0)]);
        assert!(baca_tempelan(&format!("{A}\tx\t1.000\n{A}\tx\t2.000")).unwrap_err().contains("lebih dari sekali"));
        assert!(baca_tempelan("5.1.02.01.001.00024\tATK\t1.000").is_err());
    }

    #[test]
    fn nominal_mengisi_yang_ada_dan_menambah_yang_belum() {
        let conn = db();
        let isian = [n(A, 5000.0), n(B, 2400.0), n(C, 700.0)];
        let cek = periksa(&conn, 1, &isian).unwrap();
        assert_eq!(tindakan(&cek), [Tindakan::Ubah, Tindakan::Ubah, Tindakan::Tambah]);
        assert_eq!((cek.total_sekarang, cek.total_sesudah), (2200.0, 8100.0));
        // Pratinjau tidak mengubah apa pun
        assert_eq!(ruang_kerja::baca_isi(&conn, 1).unwrap().ringkasan().total_rincian, 2200.0);

        terapkan(&conn, 1, &isian).unwrap();
        let isi = ruang_kerja::baca_isi(&conn, 1).unwrap();
        assert_eq!(isi.ringkasan().total_rincian, 8100.0);
        let rek = &isi.sub_kegiatan[0].rekening;
        // Koefisien 12 bulan tetap, harganya yang menyesuaikan
        let b = &rek[1].pengelompokan[0].keterangan[0].item[0];
        assert_eq!((b.volume, b.harga), (12.0, 200.0));
        let c = rek.iter().find(|r| r.kode == C).unwrap();
        assert_eq!((c.pengelompokan[0].sumber_dana_id, c.pengelompokan[0].jenis.as_str()), (Some(1), "pemaketan"));
        assert_eq!(c.pengelompokan[0].keterangan[0].item[0].satuan, "Tahun");
        let rekam: i64 = conn.query_row("SELECT COUNT(*) FROM rekam", [], |r| r.get(0)).unwrap();
        assert_eq!(rekam, 2);
        assert_eq!(tindakan(&periksa(&conn, 1, &isian).unwrap()), [Tindakan::Sama; 3]);
    }

    #[test]
    fn yang_tidak_aman_dilewati_dan_yang_tidak_ditempel_dibiarkan() {
        let conn = db();
        conn.execute("UPDATE rincian_item SET realisasi = 900 WHERE id = 1", []).unwrap();
        let h = terapkan(&conn, 1, &[n(A, 800.0), n(B, 1000.0)]).unwrap();
        assert_eq!(tindakan(&h), [Tindakan::Lewati, Tindakan::Lewati]);
        assert!(h.baris[0].catatan.as_ref().unwrap().contains("realisasi"));
        assert_eq!(h.total_sesudah, 2200.0);

        conn.execute("INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (1, 'y', 'Tahun', 1, 1)", []).unwrap();
        let h = terapkan(&conn, 1, &[n(A, 9000.0)]).unwrap();
        assert!(h.baris[0].catatan.as_ref().unwrap().contains("2 item"));
        assert_eq!(h.di_luar_tempelan.iter().map(|b| (b.kode.as_str(), b.sekarang)).collect::<Vec<_>>(), [(B, 1200.0)]);
        assert!(periksa(&conn, 1, &[n("5.1.02.01.001.00024", 1.0)]).is_err());
    }

    #[test]
    fn rekening_yang_dipakai_mengikuti_rincian() {
        let conn = db();
        // Terisi dari impor SHS, tidak dipakai di rincian mana pun
        const ASING: &str = "5.1.01.02.006.00022";
        conn.execute(
            "INSERT INTO rekening (kode, uraian, level) VALUES (?1, ?1, 6), (?2, 'TPP', 6), ('5.1.01.01.001', 'Induk', 5)",
            [ASING, C],
        ).unwrap();
        let baca = |anggaran_id| -> Vec<(String, bool)> {
            get_hitungan(&conn, anggaran_id).unwrap().rekening.into_iter().map(|r| (r.kode, r.dipakai)).collect()
        };
        let harap = |dipakai: [bool; 4]| [A, B, C, ASING].map(String::from).into_iter().zip(dipakai).collect::<Vec<_>>();
        assert_eq!(baca(1), harap([true, true, false, false]));
        // Anggaran yang rincian gajinya masih kosong tetap bisa dihitung
        conn.execute_batch("INSERT INTO tahun_anggaran (id, tahun) VALUES (2, 2031); INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (2, 2);").unwrap();
        assert_eq!(baca(2), harap([true, true, true, false]));
    }

    #[test]
    fn isian_hitungan_tersimpan_per_anggaran() {
        let conn = db();
        conn.execute("INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.01.01.001', 'Induk', 5)", []).unwrap();
        let awal = get_hitungan(&conn, 1).unwrap();
        assert!(awal.isi.is_none());
        assert_eq!(awal.sub.iter().map(|s| s.id).collect::<Vec<_>>(), [1]);
        // Isian lama per sub kegiatan terbaca sampai hitungannya disimpan lagi
        conn.execute("INSERT INTO hitungan_gaji VALUES (1, 'S', '{\"kali\": 12}')", []).unwrap();
        assert_eq!(get_hitungan(&conn, 1).unwrap().isi.unwrap()["kali"], 12);
        simpan_hitungan(&conn, 1, &serde_json::json!({"kali": 13})).unwrap();
        simpan_hitungan(&conn, 1, &serde_json::json!({"kali": 14})).unwrap();
        assert_eq!(get_hitungan(&conn, 1).unwrap().isi.unwrap()["kali"], 14);
    }
}
