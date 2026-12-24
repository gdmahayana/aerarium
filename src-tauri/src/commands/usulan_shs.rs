//! Usulan item SHS baru: pilih item yang harganya belum ada di SHS resmi, lengkapi kode
//! kelompok asetnya, lalu ekspor ke format Excel usulan.
//!
//! Kode kelompok tidak ditebak dari pola angkanya. Yang diisi otomatis hanya pasangan
//! kelompok dan rekening yang tertulis di daftar kodefikasi (`data/kelompok-aset.csv`);
//! pasangan dari SHS resmi dan usulan sebelumnya hanya menjadi saran.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook, XlsxError};
use serde::{Deserialize, Serialize};

use super::nomenklatur::kunci_kode;
use super::tautan_shs::{harga_sama, kunci, ITEM_SAMPAI_SUB, REKENING_GAJI};

type Hasil<T> = rusqlite::Result<T>;

const DAFTAR: &str = include_str!("../data/kelompok-aset.csv");

/// Urutan jenis standar harga di kolom Kelompok: 1 SSH, 2 HSPK, 3 ASB, 4 SBU.
const JENIS: [&str; 4] = ["SSH", "HSPK", "ASB", "SBU"];

// ── Daftar kelompok aset ─────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct KelompokAset {
    pub kode: String,
    pub uraian: String,
    /// SSH, HSPK, ASB, atau SBU; kosong bila tidak tertulis di daftar
    pub jenis: String,
    /// Rekening pasangannya tanpa nol di depan, karena daftar ini memakai format lama
    /// (5.1.02.02.02.0001) sedangkan SIPD memakai 5.1.02.02.002.00001
    pub kunci_rekening: String,
}

/// Kelompok yang bisa dipakai di usulan, yaitu yang kodenya lengkap 6 tingkat.
pub fn daftar_kelompok() -> &'static [KelompokAset] {
    static ISI: OnceLock<Vec<KelompokAset>> = OnceLock::new();
    ISI.get_or_init(|| {
        csv::Reader::from_reader(DAFTAR.as_bytes())
            .records()
            .filter_map(Result::ok)
            .filter(|r| r[0].split('.').count() == 6)
            .map(|r| KelompokAset {
                kode: r[0].to_string(),
                uraian: r[1].to_string(),
                jenis: r[2].to_string(),
                kunci_rekening: if r[3].is_empty() { String::new() } else { kunci_kode(&r[3]) },
            })
            .collect()
    })
}

/// Kelompok yang pernah dipasangkan dengan sebuah rekening.
#[derive(Debug, Serialize, PartialEq)]
pub struct Saran {
    pub kunci_rekening: String,
    pub kode: String,
    pub jenis: String,
    /// "shs" (SHS resmi tahun ini) atau "usulan" (usulan di Aerarium)
    pub sumber: &'static str,
    pub jumlah: i64,
}

pub fn saran(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Saran>> {
    let mut hasil = Vec::new();
    for (sumber, sql) in [
        ("usulan", "SELECT rekening, kode, kelompok, COUNT(*) FROM usulan_shs_item
                    WHERE rekening <> '' AND kode <> '' AND ?1 > 0 GROUP BY 1, 2, 3 ORDER BY 4 DESC, 2"),
        ("shs", "SELECT sr.kode_rekening, s.kode_kelompok, s.jenis, COUNT(DISTINCT s.id) FROM shs s
                 JOIN shs_rekening sr ON sr.shs_id = s.id
                 WHERE s.tahun_anggaran_id = ?1 AND s.sumber = 'resmi' AND COALESCE(s.kode_kelompok, '') <> ''
                 GROUP BY 1, 2, 3 ORDER BY 4 DESC, 2"),
    ] {
        let mut stmt = conn.prepare(sql)?;
        let baris = stmt.query_map([tahun_id], |r| {
            Ok(Saran {
                kunci_rekening: kunci_kode(&r.get::<_, String>(0)?),
                kode: r.get(1)?,
                jenis: r.get(2)?,
                sumber,
                jumlah: r.get(3)?,
            })
        })?;
        hasil.extend(baris.collect::<Hasil<Vec<_>>>()?);
    }
    Ok(hasil)
}

// ── Usulan ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Baris {
    pub kode: String,
    pub uraian: String,
    pub spesifikasi: String,
    pub satuan: String,
    pub harga: Option<f64>,
    pub rekening: String,
    /// SSH, HSPK, ASB, SBU, atau kosong
    pub kelompok: String,
    /// Item dengan isi dan harga ini sudah ada di SHS resmi
    #[serde(default)]
    pub sudah_resmi: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usulan {
    pub id: i64,
    pub nomor: String,
    pub judul: String,
    pub nama: String,
    pub jabatan: String,
    pub opd: String,
    /// Awalan nama berkas, mis. DPMD
    pub singkatan: String,
    pub diajukan: bool,
    pub baris: Vec<Baris>,
}

type Kunci = (String, String, String);

/// Harga di SHS resmi menurut uraian, spesifikasi, dan satuan.
fn harga_resmi(conn: &Connection, tahun_id: i64) -> Hasil<HashMap<Kunci, Vec<f64>>> {
    let mut peta = HashMap::<Kunci, Vec<f64>>::new();
    let mut stmt = conn.prepare(
        "SELECT uraian, COALESCE(spesifikasi, ''), satuan, harga FROM shs
         WHERE tahun_anggaran_id = ?1 AND sumber = 'resmi' AND harga > 0 ORDER BY id",
    )?;
    let mut baris = stmt.query([tahun_id])?;
    while let Some(r) = baris.next()? {
        let k = kunci(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?);
        peta.entry(k).or_default().push(r.get(3)?);
    }
    Ok(peta)
}

fn baca_baris(conn: &Connection, usulan_id: i64) -> Hasil<Vec<Baris>> {
    conn.prepare(
        "SELECT kode, uraian, spesifikasi, satuan, harga, rekening, kelompok
         FROM usulan_shs_item WHERE usulan_id = ?1 ORDER BY urutan",
    )?
    .query_map([usulan_id], |r| {
        Ok(Baris {
            kode: r.get(0)?,
            uraian: r.get(1)?,
            spesifikasi: r.get(2)?,
            satuan: r.get(3)?,
            harga: r.get(4)?,
            rekening: r.get(5)?,
            kelompok: r.get(6)?,
            sudah_resmi: false,
        })
    })?
    .collect()
}

fn baca(conn: &Connection, id: i64) -> Hasil<Option<Usulan>> {
    let usulan = conn
        .query_row(
            "SELECT nomor, judul, nama, jabatan, opd, singkatan, diajukan FROM usulan_shs WHERE id = ?1",
            [id],
            |r| {
                Ok(Usulan {
                    id,
                    nomor: r.get(0)?,
                    judul: r.get(1)?,
                    nama: r.get(2)?,
                    jabatan: r.get(3)?,
                    opd: r.get(4)?,
                    singkatan: r.get(5)?,
                    diajukan: r.get(6)?,
                    baris: Vec::new(),
                })
            },
        )
        .optional()?;
    usulan.map(|u| Ok(Usulan { baris: baca_baris(conn, id)?, ..u })).transpose()
}

/// Usulan tahun itu, yang terbaru lebih dulu.
pub fn semua(conn: &Connection, tahun_id: i64) -> Hasil<Vec<Usulan>> {
    let resmi = harga_resmi(conn, tahun_id)?;
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM usulan_shs WHERE tahun_anggaran_id = ?1 ORDER BY id DESC")?
        .query_map([tahun_id], |r| r.get(0))?
        .collect::<Hasil<_>>()?;
    let mut hasil = Vec::new();
    for id in ids {
        let Some(mut u) = baca(conn, id)? else { continue };
        for b in &mut u.baris {
            b.sudah_resmi = b.harga.is_some_and(|h| {
                resmi
                    .get(&kunci(&b.uraian, &b.spesifikasi, &b.satuan))
                    .is_some_and(|harga| harga.iter().any(|x| harga_sama(*x, h)))
            });
        }
        hasil.push(u);
    }
    Ok(hasil)
}

/// Usulan kosong. Pengusulnya mengikuti usulan terakhir, dari tahun mana pun.
pub fn buat(conn: &Connection, tahun_id: i64) -> Hasil<i64> {
    let terakhir: Option<[String; 4]> = conn
        .query_row("SELECT nama, jabatan, opd, singkatan FROM usulan_shs ORDER BY id DESC LIMIT 1", [], |r| {
            Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?])
        })
        .optional()?;
    let [nama, jabatan, opd, singkatan] = terakhir.unwrap_or_else(|| {
        ["", "", "Dinas Pemberdayaan Masyarakat dan Desa", "DPMD"].map(String::from)
    });
    conn.execute(
        "INSERT INTO usulan_shs (tahun_anggaran_id, nama, jabatan, opd, singkatan) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![tahun_id, nama, jabatan, opd, singkatan],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Simpan seluruh isi usulan, menggantikan yang lama.
pub fn simpan(conn: &Connection, u: &Usulan) -> Result<(), String> {
    let jalankan = || -> Hasil<usize> {
        let tx = conn.unchecked_transaction()?;
        let n = tx.execute(
            "UPDATE usulan_shs SET nomor = ?2, judul = ?3, nama = ?4, jabatan = ?5, opd = ?6, singkatan = ?7, diajukan = ?8
             WHERE id = ?1",
            params![u.id, u.nomor, u.judul, u.nama, u.jabatan, u.opd, u.singkatan, u.diajukan],
        )?;
        if n == 0 {
            return Ok(0);
        }
        tx.execute("DELETE FROM usulan_shs_item WHERE usulan_id = ?1", [u.id])?;
        for (i, b) in u.baris.iter().enumerate() {
            tx.execute(
                "INSERT INTO usulan_shs_item (usulan_id, urutan, kode, uraian, spesifikasi, satuan, harga, rekening, kelompok)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![u.id, i as i64, b.kode, b.uraian, b.spesifikasi, b.satuan, b.harga, b.rekening, b.kelompok],
            )?;
        }
        tx.commit()?;
        Ok(n)
    };
    match jalankan().map_err(|e| e.to_string())? {
        0 => Err("Usulan ini sudah dihapus".into()),
        _ => Ok(()),
    }
}

pub fn hapus(conn: &Connection, id: i64) -> Hasil<()> {
    conn.execute("DELETE FROM usulan_shs WHERE id = ?1", [id]).map(|_| ())
}

// ── Item yang harganya belum ada ─────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct Calon {
    pub uraian: String,
    pub spesifikasi: String,
    pub satuan: String,
    pub harga: f64,
    pub rekening: String,
    /// Harga di SHS resmi untuk item yang sama. Kosong berarti itemnya belum ada.
    pub harga_resmi: Vec<f64>,
    /// Kode sub kegiatan yang memakainya
    pub sub: Vec<String>,
    pub sudah_diusulkan: bool,
}

#[derive(Debug, Serialize)]
pub struct DaftarCalon {
    /// Tahun ini punya SHS resmi. Tanpa itu semua item tampak belum ada harganya.
    pub ada_resmi: bool,
    pub calon: Vec<Calon>,
}

/// Item rincian yang harganya tidak ada di SHS resmi. Item yang sama di beberapa sub
/// kegiatan menjadi satu calon. Gaji dan sub kegiatan bebas SHS tidak ikut.
pub fn calon(conn: &Connection, anggaran_id: i64) -> Hasil<DaftarCalon> {
    let tahun_id: i64 =
        conn.query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))?;
    let resmi = harga_resmi(conn, tahun_id)?;
    // Harga di usulan boleh sudah diperbarui, jadi yang dicocokkan hanya itemnya
    let diusulkan: HashSet<Kunci> = semua(conn, tahun_id)?
        .iter()
        .flat_map(|u| &u.baris)
        .map(|b| kunci(&b.uraian, &b.spesifikasi, &b.satuan))
        .collect();

    let mut hasil = Vec::<Calon>::new();
    let mut letak = HashMap::<(Kunci, i64, String), usize>::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT ri.uraian, COALESCE(ri.spesifikasi, ''), ri.satuan, COALESCE(ri.satuan2, ''),
                COALESCE(ri.satuan3, ''), COALESCE(ri.satuan4, ''), ri.harga, r.kode, m.kode, s.harga, s.satuan
         FROM {ITEM_SAMPAI_SUB}
         JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
         LEFT JOIN shs s ON s.id = ri.shs_id AND s.sumber = 'resmi'
         WHERE ask.anggaran_id = ?1 AND ask.bebas_shs = 0 AND ri.harga > 0 AND NOT ({REKENING_GAJI})
         ORDER BY r.kode, ri.uraian, ri.spesifikasi, m.kode, ri.id"
    ))?;
    let mut baris = stmt.query([anggaran_id])?;
    while let Some(r) = baris.next()? {
        let (uraian, spesifikasi): (String, String) = (r.get(0)?, r.get(1)?);
        let (harga, rekening, sub): (f64, String, String) = (r.get(6)?, r.get(7)?, r.get(8)?);
        let (tertaut, satuan_shs): (Option<f64>, Option<String>) = (r.get(9)?, r.get(10)?);

        // Harga satuan bisa menempel di koefisien mana pun, sama seperti saat mencocokkan SHS
        let mut harga_resmi: Vec<f64> = tertaut.into_iter().collect();
        for i in 2..6 {
            let satuan: String = r.get(i)?;
            harga_resmi.extend(resmi.get(&kunci(&uraian, &spesifikasi, &satuan)).into_iter().flatten());
        }
        if harga_resmi.iter().any(|h| harga_sama(*h, harga)) {
            continue;
        }
        harga_resmi.sort_by(f64::total_cmp);
        harga_resmi.dedup_by(|a, b| harga_sama(*a, *b));

        let satuan = satuan_shs.map_or_else(|| r.get(2), Ok)?;
        let k = kunci(&uraian, &spesifikasi, &satuan);
        let i = *letak.entry((k.clone(), (harga * 100.0).round() as i64, rekening.clone())).or_insert_with(|| {
            hasil.push(Calon {
                sudah_diusulkan: diusulkan.contains(&k),
                uraian,
                spesifikasi,
                satuan,
                harga,
                rekening,
                harga_resmi,
                sub: Vec::new(),
            });
            hasil.len() - 1
        });
        if !hasil[i].sub.contains(&sub) {
            hasil[i].sub.push(sub);
        }
    }
    Ok(DaftarCalon { ada_resmi: !resmi.is_empty(), calon: hasil })
}

// ── Ekspor ───────────────────────────────────────────────────────────────────

const JUDUL: [&str; 7] = ["Kode", "Uraian", "Spesifikasi", "Satuan", "Harga", "Rekening 1", "Kelompok"];
const LEBAR: [f64; 7] = [22.57, 56.14, 24.0, 14.0, 19.71, 27.43, 10.8];
const FORMAT_HARGA: &str = r#"_-* #,##0_-;\-* #,##0_-;_-* "-"_-;_-@_-"#;
const FORMAT_HARGA_DESIMAL: &str = r#"_-* #,##0.00_-;\-* #,##0.00_-;_-* "-"_-;_-@_-"#;
const TINGGI: f64 = 31.9;

/// Tulis satu usulan ke format Excel DPMD. Mengembalikan jumlah itemnya.
pub fn ekspor(conn: &Connection, id: i64, path: &str) -> Result<usize, String> {
    let u = baca(conn, id).map_err(|e| e.to_string())?.ok_or("Usulan ini sudah dihapus")?;
    tulis(&u, path).map_err(|e| e.to_string())?;
    Ok(u.baris.len())
}

fn tulis(u: &Usulan, path: &str) -> Result<(), XlsxError> {
    let huruf = Format::new().set_font_name("Times New Roman").set_font_size(11.0);
    let sel = huruf.clone().set_border(FormatBorder::Thin).set_align(FormatAlign::Top).set_text_wrap();
    let tengah = sel.clone().set_align(FormatAlign::Center);
    let kiri = sel.set_align(FormatAlign::Left);
    let bulat = tengah.clone().set_num_format(FORMAT_HARGA);
    let desimal = tengah.clone().set_num_format(FORMAT_HARGA_DESIMAL);

    let mut buku = Workbook::new();
    let lembar = buku.add_worksheet().set_name("SHS")?;
    lembar.set_landscape().set_paper_size(5).set_print_fit_to_pages(1, 0);
    for (i, l) in LEBAR.iter().enumerate() {
        lembar.set_column_width(i as u16, *l)?;
    }
    for (i, (label, isi)) in [("Nama", &u.nama), ("Jabatan", &u.jabatan), ("Nama OPD", &u.opd)].iter().enumerate() {
        lembar.write_with_format(i as u32, 0, format!("{label} : {}", isi.trim()), &huruf)?;
    }
    for (i, j) in JUDUL.iter().enumerate() {
        lembar.write_with_format(4, i as u16, *j, &tengah)?;
    }
    lembar.set_row_height(4, TINGGI)?;
    for (i, b) in u.baris.iter().enumerate() {
        let r = 5 + i as u32;
        // Uraian yang lebih dari dua baris tetap terbaca utuh
        let baris_teks = (b.uraian.chars().count().div_ceil(50)).max(b.spesifikasi.chars().count().div_ceil(20)).max(2);
        lembar.set_row_height(r, TINGGI / 2.0 * baris_teks as f64)?;
        for (kolom, teks, format) in [
            (0, &b.kode, &tengah),
            (1, &b.uraian, &kiri),
            (2, &b.spesifikasi, &tengah),
            (3, &b.satuan, &tengah),
            (5, &b.rekening, &tengah),
        ] {
            // Tempelan bisa membawa baris baru
            match teks.split_whitespace().collect::<Vec<_>>().join(" ").as_str() {
                "" => lembar.write_blank(r, kolom, format)?,
                t => lembar.write_with_format(r, kolom, t, format)?,
            };
        }
        match b.harga {
            Some(h) => lembar.write_with_format(r, 4, h, if h.fract() == 0.0 { &bulat } else { &desimal })?,
            None => lembar.write_blank(r, 4, &bulat)?,
        };
        match JENIS.iter().position(|j| *j == b.kelompok) {
            Some(n) => lembar.write_with_format(r, 6, n as u32 + 1, &tengah)?,
            None => lembar.write_blank(r, 6, &tengah)?,
        };
    }
    buku.save(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{open_workbook, Data, Reader, Xlsx};

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(
            "INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027), (2, 2028);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO rekening (id, kode, uraian, level) VALUES
                (901, '5.1.02.02.002.90001', 'Iuran', 6), (902, '5.1.01.01.001.90001', 'Gaji', 6);
             INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, kode_kelompok, uraian, satuan, harga) VALUES
                (1, 1, 'SSH', 'resmi', 'a', '1.1.12.01.03.0001', 'Pensil', 'Buah', 1000),
                (2, 1, 'SBU', 'resmi', 'b', '8.1.02.02.01.0033', 'Iuran JKK', 'Orang / Bulan', 4000),
                (3, 1, 'SSH', 'rencana', 'c', NULL, 'Meja', 'Buah', 500);
             INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (2, '5.1.02.02.002.90001');
             INSERT INTO master_program (id, kode, uraian) VALUES (901, '1', 'P');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (901, 901, '1.1', 'K');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
                (901, 901, '1.1.1', 'S1'), (902, 901, '1.1.2', 'S2'), (903, 901, '1.1.3', 'Bebas');
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, bebas_shs) VALUES
                (1, 1, 901, 0), (2, 1, 902, 0), (3, 1, 903, 1);
             INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES
                (1, 1, 901), (2, 2, 901), (3, 1, 902), (4, 3, 901);
             INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x'), (4, 4, 'x');
             INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x'), (4, 4, 'x');",
        )
        .unwrap();
        conn
    }

    fn item(conn: &Connection, ket: i64, shs: Option<i64>, uraian: &str, satuan: &str, harga: f64) {
        conn.execute(
            "INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, volume, satuan, harga) VALUES (?1, ?2, ?3, 1, ?4, ?5)",
            params![ket, shs, uraian, satuan, harga],
        )
        .unwrap();
    }

    fn baris(kode: &str, uraian: &str, satuan: &str, harga: f64, rekening: &str) -> Baris {
        Baris {
            kode: kode.into(),
            uraian: uraian.into(),
            spesifikasi: String::new(),
            satuan: satuan.into(),
            harga: Some(harga),
            rekening: rekening.into(),
            kelompok: "SBU".into(),
            sudah_resmi: false,
        }
    }

    #[test]
    fn hanya_item_yang_harganya_belum_ada() {
        let conn = db();
        item(&conn, 1, None, "pensil ", "buah", 1000.0); // ada di SHS walau belum tertaut
        item(&conn, 1, Some(2), "Iuran JKK", "Orang / Bulan", 4046.0); // harganya lain
        item(&conn, 1, Some(3), "Meja", "Buah", 500.0); // baru SHS rencana
        item(&conn, 2, None, "Meja", "Buah", 500.0); // sama, di sub kegiatan lain
        item(&conn, 3, None, "Gaji pokok", "Tahun", 9.0);
        item(&conn, 4, None, "Bebas", "Buah", 9.0);

        let d = calon(&conn, 1).unwrap();
        assert!(d.ada_resmi);
        let ringkas: Vec<_> =
            d.calon.iter().map(|c| (c.uraian.as_str(), c.harga_resmi.clone(), c.sub.len(), c.sudah_diusulkan)).collect();
        assert_eq!(ringkas, [("Iuran JKK", vec![4000.0], 1, false), ("Meja", vec![], 2, false)]);

        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.baris = vec![baris("", "Meja", "Buah", 600.0, "")];
        simpan(&conn, &u).unwrap();
        assert!(calon(&conn, 1).unwrap().calon[1].sudah_diusulkan);
        u.baris[0].harga = Some(500.0);
        simpan(&conn, &u).unwrap();

        // Begitu SHS resminya terbit, item hilang dari calon dan baris usulan menandainya
        conn.execute("UPDATE shs SET sumber = 'resmi' WHERE id = 3", []).unwrap();
        assert_eq!(calon(&conn, 1).unwrap().calon.len(), 1);
        assert!(semua(&conn, 1).unwrap()[0].baris[0].sudah_resmi);
    }

    #[test]
    fn pasangan_rekening_dibaca_dari_daftar() {
        let cari = |rekening: &str| -> Vec<&str> {
            let k = kunci_kode(rekening);
            daftar_kelompok().iter().filter(|d| d.kunci_rekening == k).map(|d| d.kode.as_str()).collect()
        };
        assert_eq!(cari("5.1.02.02.002.00001"), ["8.1.02.02.02.0001"]);
        // Nomornya tidak berpola: rekening .00024 berpasangan dengan .0001
        assert_eq!(cari("5.1.02.01.001.00024"), ["1.1.12.01.03.0001"]);
        // Iuran PPPK paruh waktu tidak ada di daftar, jadi tidak boleh ada tebakan
        assert!(cari("5.1.02.02.002.00021").is_empty());
        assert!(daftar_kelompok().iter().all(|d| d.jenis.is_empty() || JENIS.contains(&d.jenis.as_str())));
    }

    #[test]
    fn saran_dari_shs_dan_usulan() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        u.nama = "Perencana".into();
        u.baris = vec![baris("8.1.02.02.01.0030", "JKN", "Orang / Bulan", 1.0, "5.1.02.02.002.90001")];
        simpan(&conn, &u).unwrap();
        let s = saran(&conn, 1).unwrap();
        let ringkas: Vec<_> = s.iter().map(|s| (s.sumber, s.kode.as_str(), s.jenis.as_str(), s.jumlah)).collect();
        assert_eq!(ringkas, [("usulan", "8.1.02.02.01.0030", "SBU", 1), ("shs", "8.1.02.02.01.0033", "SBU", 1)]);

        // Pengusul diteruskan ke usulan berikutnya, juga di tahun lain
        let baru = buat(&conn, 2).unwrap();
        assert_eq!(baca(&conn, baru).unwrap().unwrap().nama, "Perencana");
        hapus(&conn, id).unwrap();
        assert!(simpan(&conn, &u).is_err());
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM usulan_shs_item", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn ekspor_mengikuti_format_usulan() {
        let conn = db();
        let id = buat(&conn, 1).unwrap();
        let mut u = baca(&conn, id).unwrap().unwrap();
        (u.nama, u.jabatan) = ("Nama Pengusul".into(), "Perencana".into());
        u.baris = vec![
            baris("8.1.02.02.02.0001", "Iuran perangkat desa", "Tahun", 2_525_473_608.0, "5.1.02.02.002.00001"),
            Baris { harga: None, kelompok: String::new(), ..baris("", "Belum lengkap", "Buah", 0.0, "") },
        ];
        simpan(&conn, &u).unwrap();
        let path = std::env::temp_dir().join(format!("aerarium-usulan-{}.xlsx", std::process::id()));
        assert_eq!(ekspor(&conn, id, path.to_str().unwrap()).unwrap(), 2);
        let mut buku: Xlsx<_> = open_workbook(&path).unwrap();
        let isi = buku.worksheet_range("SHS").unwrap();
        std::fs::remove_file(&path).ok();
        let teks = |r, k| isi.get_value((r, k)).map(Data::to_string).unwrap_or_default();
        assert_eq!(teks(0, 0), "Nama : Nama Pengusul");
        assert_eq!(teks(2, 0), "Nama OPD : Dinas Pemberdayaan Masyarakat dan Desa");
        assert_eq!((0..7).map(|k| teks(4, k)).collect::<Vec<_>>(), JUDUL);
        assert_eq!(
            (0..7).map(|k| teks(5, k)).collect::<Vec<_>>(),
            ["8.1.02.02.02.0001", "Iuran perangkat desa", "", "Tahun", "2525473608", "5.1.02.02.002.00001", "4"]
        );
        assert_eq!((teks(6, 4), teks(6, 6)), (String::new(), String::new()));
    }
}
