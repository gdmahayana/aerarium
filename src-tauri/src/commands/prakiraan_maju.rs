//! Prakiraan maju: perkiraan kebutuhan tahun berikutnya per sub kegiatan (Permendagri 77/2020),
//! yang mengisi "Alokasi Tahun +1" di RKA-Belanja dan kolom terakhir RKA Rekap Belanja.
//!
//! Hitungan awalnya pagu tahun ini ditambah persen kenaikan per jenis belanja, menurut susunan
//! rinciannya. Perencana bisa mengganti tiap sub kegiatan dengan angkanya sendiri; nol berarti
//! tidak dianggarkan lagi. Angka itu memakai id master, jadi bertahan antar uji coba, dan tidak
//! masuk ke rekam atau tag resmi.

use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::{Format, FormatAlign, Formula, Workbook};

use super::jalur::NamaJalur;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::ancer_ancer::baca_nominal;
use super::nama_tahun::{uraian, TAHUN_ANGGARAN};

type Hasil<T> = Result<T, String>;

fn s(e: impl ToString) -> String {
    e.to_string()
}

/// Nilai per jenis belanja: jumlah rupiah atau persen kenaikan
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PerJenis {
    pub pegawai: f64,
    pub barang_jasa: f64,
    pub modal: f64,
    /// Hibah, bantuan, belanja tidak terduga, dan transfer
    pub lain: f64,
}

#[derive(Debug, Serialize)]
pub struct SubPrakiraan {
    pub id: i64,
    pub master_id: i64,
    pub kode: String,
    pub uraian: String,
    pub program_kode: String,
    pub program_uraian: String,
    pub pagu: f64,
    /// Pagu ditambah kenaikan
    pub hitungan: f64,
    /// Angka yang diisi perencana; None berarti mengikuti hitungan
    pub nilai: Option<f64>,
}

impl SubPrakiraan {
    fn prakiraan(&self) -> f64 {
        self.nilai.unwrap_or(self.hitungan)
    }
}

#[derive(Debug, Serialize)]
pub struct Prakiraan {
    pub persen: PerJenis,
    pub sub: Vec<SubPrakiraan>,
}

#[derive(Debug, Serialize)]
pub struct BarisTempel {
    pub master_id: i64,
    pub kode: String,
    pub uraian: String,
    pub nilai: f64,
}

#[derive(Debug, Serialize)]
pub struct Tempelan {
    pub baris: Vec<BarisTempel>,
    /// Baris yang nominalnya nol. Di RKA cetakan SIPD nol berarti belum diisi, jadi dilewati
    pub nol: usize,
    /// Kode yang tidak ada di anggaran ini
    pub tidak_dikenal: Vec<String>,
}

/// Susunan rincian menentukan rata-rata kenaikannya. Dikalikan ke pagu, bukan ke rincian, supaya
/// bagian pagu yang belum dirinci ikut terhitung. Tanpa rincian dianggap barang dan jasa.
fn hitung(pagu: f64, rincian: &PerJenis, persen: &PerJenis) -> f64 {
    let bagian = [
        (rincian.pegawai, persen.pegawai),
        (rincian.barang_jasa, persen.barang_jasa),
        (rincian.modal, persen.modal),
        (rincian.lain, persen.lain),
    ];
    let total: f64 = bagian.iter().map(|(n, _)| n).sum();
    let dasar = if pagu > 0.0 { pagu } else { total };
    let kenaikan =
        if total > 0.0 { bagian.iter().map(|(n, p)| n * p).sum::<f64>() / total } else { persen.barang_jasa };
    (dasar * (1.0 + kenaikan / 100.0)).round()
}

pub fn get(conn: &Connection, anggaran_id: i64) -> Hasil<Prakiraan> {
    let persen = conn
        .query_row(
            "SELECT pegawai, barang_jasa, modal, lain FROM prakiraan_maju WHERE anggaran_id = ?1",
            [anggaran_id],
            |r| Ok(PerJenis { pegawai: r.get(0)?, barang_jasa: r.get(1)?, modal: r.get(2)?, lain: r.get(3)? }),
        )
        .optional()
        .map_err(s)?
        .unwrap_or_default();

    let mut rincian: HashMap<i64, PerJenis> = HashMap::new();
    let mut stmt = conn
        .prepare(
            "SELECT rr.anggaran_sub_kegiatan_id, r.kode,
                    SUM(ri.volume * COALESCE(ri.koef2, 1) * COALESCE(ri.koef3, 1) * COALESCE(ri.koef4, 1)
                        * ri.harga * (1 + ri.ppn / 100.0))
             FROM rincian_item ri
             JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
             JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
             JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
             JOIN rekening r ON r.id = rr.rekening_id
             JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
             WHERE ask.anggaran_id = ?1 GROUP BY rr.id",
        )
        .map_err(s)?;
    let baris = stmt
        .query_map([anggaran_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))
        .map_err(s)?;
    for b in baris {
        let (sub, kode, jumlah) = b.map_err(s)?;
        let r = rincian.entry(sub).or_default();
        *(if kode.starts_with("5.1.01") {
            &mut r.pegawai
        } else if kode.starts_with("5.1.02") {
            &mut r.barang_jasa
        } else if kode.starts_with("5.2") {
            &mut r.modal
        } else {
            &mut r.lain
        }) += jumlah;
    }

    let mut stmt = conn
        .prepare(
            &format!("SELECT ask.id, m.id, m.kode, {}, p.kode, {}, ask.pagu, pm.nilai
             FROM anggaran_sub_kegiatan ask
             JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
             JOIN master_kegiatan k ON k.id = m.master_kegiatan_id
             JOIN master_program p ON p.id = k.master_program_id
             LEFT JOIN prakiraan_maju_sub pm
                ON pm.anggaran_id = ask.anggaran_id AND pm.master_sub_kegiatan_id = m.id
             WHERE ask.anggaran_id = ?1 ORDER BY m.kode",
             uraian("master_sub_kegiatan", "m", TAHUN_ANGGARAN), uraian("master_program", "p", TAHUN_ANGGARAN)),
        )
        .map_err(s)?;
    let sub = stmt
        .query_map([anggaran_id], |r| {
            let (id, pagu): (i64, f64) = (r.get(0)?, r.get(6)?);
            Ok(SubPrakiraan {
                id,
                master_id: r.get(1)?,
                kode: r.get(2)?,
                uraian: r.get(3)?,
                program_kode: r.get(4)?,
                program_uraian: r.get(5)?,
                pagu,
                hitungan: hitung(pagu, &rincian.get(&id).copied().unwrap_or_default(), &persen),
                nilai: r.get(7)?,
            })
        })
        .map_err(s)?
        .collect::<rusqlite::Result<_>>()
        .map_err(s)?;
    Ok(Prakiraan { persen, sub })
}

pub fn simpan_persen(conn: &Connection, anggaran_id: i64, p: &PerJenis) -> Hasil<()> {
    if [p.pegawai, p.barang_jasa, p.modal, p.lain].iter().any(|n| !(0.0..=1000.0).contains(n)) {
        return Err("Persen kenaikan harus antara 0 dan 1.000".into());
    }
    conn.execute(
        "INSERT INTO prakiraan_maju (anggaran_id, pegawai, barang_jasa, modal, lain) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (anggaran_id) DO UPDATE SET pegawai = excluded.pegawai, barang_jasa = excluded.barang_jasa,
            modal = excluded.modal, lain = excluded.lain",
        params![anggaran_id, p.pegawai, p.barang_jasa, p.modal, p.lain],
    )
    .map_err(s)?;
    Ok(())
}

/// Isi angka sendiri untuk beberapa sub kegiatan. None mengembalikannya ke hitungan.
pub fn simpan_nilai(conn: &Connection, anggaran_id: i64, nilai: &[(i64, Option<f64>)]) -> Hasil<()> {
    let tx = conn.unchecked_transaction().map_err(s)?;
    for (master_id, n) in nilai {
        match n {
            Some(n) if !n.is_finite() || *n < 0.0 => return Err("Prakiraan maju tidak boleh kurang dari nol".into()),
            Some(n) => tx.execute(
                "INSERT INTO prakiraan_maju_sub (anggaran_id, master_sub_kegiatan_id, nilai) VALUES (?1, ?2, ?3)
                 ON CONFLICT (anggaran_id, master_sub_kegiatan_id) DO UPDATE SET nilai = excluded.nilai",
                params![anggaran_id, master_id, n],
            ),
            None => tx.execute(
                "DELETE FROM prakiraan_maju_sub WHERE anggaran_id = ?1 AND master_sub_kegiatan_id = ?2",
                params![anggaran_id, master_id],
            ),
        }
        .map_err(s)?;
    }
    tx.commit().map_err(s)
}

/// Kode sub kegiatan di awal sel, mis. "2.13.01.2.01.0001 Penyusunan Dokumen"
fn kode_sub(sel: &str) -> Option<&str> {
    let kata = sel.split_whitespace().next()?;
    let ruas: Vec<_> = kata.split('.').collect();
    let angka = |r: &&str| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit());
    (ruas.len() == 6 && ruas[5].len() == 4 && ruas.iter().all(|r| angka(&r))).then_some(kata)
}

/// Tiap baris berisi kode sub kegiatan dan nominal di kolom terakhir. Baris lain dilewati.
pub fn baca_tempelan(conn: &Connection, anggaran_id: i64, teks: &str) -> Hasil<Tempelan> {
    let sub = get(conn, anggaran_id)?.sub;
    let mut hasil = Tempelan { baris: Vec::new(), nol: 0, tidak_dikenal: Vec::new() };
    for baris in teks.lines() {
        let mut sel: Vec<&str> = baris.split(['\t', ';']).map(str::trim).filter(|c| !c.is_empty()).collect();
        // Disalin dari PDF atau pesan: tanpa kolom, nominalnya kata terakhir
        if let [satu] = sel[..] {
            sel = satu.rsplit_once(char::is_whitespace).map(|(a, b)| vec![a, b]).unwrap_or(sel);
        }
        let Some((i, kode)) = sel.iter().enumerate().find_map(|(i, c)| kode_sub(c).map(|k| (i, k))) else { continue };
        let Some(nilai) = sel[i + 1..].last().and_then(|c| baca_nominal(c)) else { continue };
        match sub.iter().find(|x| x.kode == kode) {
            None => hasil.tidak_dikenal.push(kode.to_string()),
            Some(_) if nilai == 0.0 => hasil.nol += 1,
            Some(x) => {
                hasil.baris.retain(|b| b.master_id != x.master_id);
                hasil.baris.push(BarisTempel {
                    master_id: x.master_id,
                    kode: x.kode.clone(),
                    uraian: x.uraian.clone(),
                    nilai,
                });
            }
        }
    }
    if hasil.baris.is_empty() && hasil.nol == 0 && hasil.tidak_dikenal.is_empty() {
        return Err("Tidak ada baris yang berisi kode sub kegiatan dan nominal".into());
    }
    Ok(hasil)
}

pub fn ekspor(conn: &Connection, anggaran_id: i64, path: &str) -> Hasil<usize> {
    let tahun: i64 = conn
        .query_row(
            "SELECT t.tahun FROM anggaran a JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE a.id = ?1",
            [anggaran_id],
            |r| r.get(0),
        )
        .map_err(s)?;
    let sub = get(conn, anggaran_id)?.sub;
    tulis(&sub, &super::jalur::baca(conn, tahun)?, tahun, path).map_err(s)?;
    Ok(sub.len())
}

fn tulis(sub: &[SubPrakiraan], jalur: &NamaJalur, tahun: i64, path: &str) -> Result<(), rust_xlsxwriter::XlsxError> {
    let mut buku = Workbook::new();
    let lembar = buku.add_worksheet();
    let tebal = Format::new().set_bold();
    let kepala = Format::new().set_bold().set_text_wrap().set_align(FormatAlign::Center);
    let angka = Format::new().set_num_format("#,##0");
    let total = Format::new().set_num_format("#,##0").set_bold();
    let bungkus = Format::new().set_text_wrap().set_align(FormatAlign::Top);

    lembar.write_with_format(0, 0, format!("Prakiraan Maju {}", tahun + 1), &tebal)?;
    let judul = ["Kode", "Sub Kegiatan", &format!("Pagu {tahun}"), &format!("Prakiraan Maju {}", tahun + 1), "Selisih"];
    for (i, j) in judul.iter().enumerate() {
        lembar.write_with_format(2, i as u16, *j, &kepala)?;
    }
    for (i, lebar) in [20.0, 60.0, 18.0, 18.0, 18.0].into_iter().enumerate() {
        lembar.set_column_width(i as u16, lebar)?;
    }
    lembar.set_freeze_panes(3, 0)?;
    let mut baris = 3;
    let mut sebelum = None;
    for x in sub {
        for k in jalur.kepala(&x.kode, sebelum) {
            lembar.write_with_format(baris, 0, &k.kode, &tebal)?;
            lembar.write_with_format(baris, 1, &k.nama, &tebal)?;
            baris += 1;
        }
        sebelum = Some(x.kode.as_str());
        let n = baris + 1;
        lembar.write(baris, 0, &x.kode)?;
        lembar.write_with_format(baris, 1, &x.uraian, &bungkus)?;
        lembar.write_with_format(baris, 2, x.pagu, &angka)?;
        lembar.write_with_format(baris, 3, x.prakiraan(), &angka)?;
        lembar.write_with_format(
            baris, 4,
            Formula::new(format!("=D{n}-C{n}")).set_result((x.prakiraan() - x.pagu).to_string()),
            &angka,
        )?;
        baris += 1;
    }
    if !sub.is_empty() {
        let (pagu, maju) = sub.iter().fold((0.0, 0.0), |(a, b), x| (a + x.pagu, b + x.prakiraan()));
        lembar.write_with_format(baris, 1, "Jumlah", &tebal)?;
        for (kolom, huruf, hasil) in [(2, 'C', pagu), (3, 'D', maju), (4, 'E', maju - pagu)] {
            let rumus = Formula::new(format!("=SUM({huruf}4:{huruf}{baris})")).set_result(hasil.to_string());
            lembar.write_with_format(baris, kolom, rumus, &total)?;
        }
    }
    buku.save(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "2.13.01.2.01.0001";
    const B: &str = "2.13.01.2.01.0002";

    /// Sub A: pagu 1.000, rincian pegawai 600 dan modal 200. Sub B: pagu 500 tanpa rincian.
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!("
            INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2099, 1);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.13.01', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '2.13.01.2.01', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (11, 1, '{A}', 'A'), (12, 1, '{B}', 'B');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1.01.01.001.00001', 'Gaji', 6), (2, '5.2.02.05.001.00005', 'Mesin', 6);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 11, 1000), (2, 1, 12, 500);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1), (2, 1, 2);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x'), (2, 2, 'x');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'x');
            INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, volume, koef2, harga) VALUES
                (1, 'Gaji', 'bln', 2, 3, 100), (2, 'Mesin', 'unit', 1, NULL, 200);
        ")).unwrap();
        conn
    }

    fn prakiraan(conn: &Connection) -> Vec<f64> {
        get(conn, 1).unwrap().sub.iter().map(|x| x.prakiraan()).collect()
    }

    #[test]
    fn hitungan_mengikuti_susunan_belanja() {
        let conn = db();
        assert_eq!(prakiraan(&conn), [1000.0, 500.0]);
        simpan_persen(&conn, 1, &PerJenis { pegawai: 8.0, barang_jasa: 10.0, modal: 0.0, lain: 0.0 }).unwrap();
        // A: tiga perempat rinciannya pegawai, jadi naik 6%. B belum dirinci, jadi barang dan jasa
        assert_eq!(prakiraan(&conn), [1060.0, 550.0]);
        assert!(simpan_persen(&conn, 1, &PerJenis { pegawai: -1.0, ..Default::default() }).is_err());
    }

    #[test]
    fn pagu_kosong_memakai_rincian() {
        let r = PerJenis { barang_jasa: 100.0, ..Default::default() };
        assert_eq!(hitung(0.0, &r, &PerJenis { barang_jasa: 5.0, ..Default::default() }), 105.0);
        assert_eq!(hitung(0.0, &PerJenis::default(), &PerJenis::default()), 0.0);
    }

    #[test]
    fn angka_sendiri_mengganti_hitungan_dan_bisa_dilepas() {
        let conn = db();
        simpan_nilai(&conn, 1, &[(11, Some(0.0)), (12, Some(700.0))]).unwrap();
        assert_eq!(prakiraan(&conn), [0.0, 700.0]);
        simpan_nilai(&conn, 1, &[(11, None)]).unwrap();
        assert_eq!(prakiraan(&conn), [1000.0, 700.0]);
        // Satu yang salah membatalkan semuanya
        assert!(simpan_nilai(&conn, 1, &[(11, Some(5.0)), (12, Some(-1.0))]).is_err());
        assert_eq!(prakiraan(&conn), [1000.0, 700.0]);
    }

    #[test]
    fn tempelan_dibaca_dari_excel_dan_pdf() {
        let conn = db();
        let teks = format!("Kode\tUraian\tTahun 2100\n{A}\tSatu\t1.000,00\t1.250.000,00\n{B} Sub dua 0,00\n2.13.09.2.01.0001\tLain\t5.000\nJumlah\t\t9.000");
        let t = baca_tempelan(&conn, 1, &teks).unwrap();
        assert_eq!(t.baris.iter().map(|b| (b.master_id, b.nilai)).collect::<Vec<_>>(), [(11, 1_250_000.0)]);
        assert_eq!((t.nol, t.tidak_dikenal), (1, vec!["2.13.09.2.01.0001".to_string()]));
        assert!(baca_tempelan(&conn, 1, "halo").is_err());
        assert_eq!(baca_tempelan(&conn, 1, &format!("{A};851726")).unwrap().baris[0].nilai, 851726.0);
    }

    #[test]
    fn ekspor_memuat_semua_sub_kegiatan() {
        let conn = db();
        let path = std::env::temp_dir().join(format!("prakiraan-maju-{}.xlsx", std::process::id()));
        assert_eq!(ekspor(&conn, 1, path.to_str().unwrap()).unwrap(), 2);
        assert!(std::fs::metadata(&path).unwrap().len() > 0);
        std::fs::remove_file(path).unwrap();
    }
}
