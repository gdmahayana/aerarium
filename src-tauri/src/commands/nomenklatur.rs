//! Impor katalog program, kegiatan, dan sub kegiatan dari CSV nomenklatur
//! Kemendagri. Unduhan Excel SIPD dibaca di `referensi_sipd.rs`. Susunan kolom: urusan, bidang urusan, program, kegiatan,
//! sub kegiatan, uraian, kinerja, indikator, satuan.

use std::collections::HashSet;

use rusqlite::{params, Connection};
use serde::Serialize;

use super::nama_tahun;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Tingkat {
    Program,
    Kegiatan,
    SubKegiatan,
}

#[derive(Debug)]
struct Baris {
    tingkat: Tingkat,
    kode: String,
    uraian: String,
    kinerja: String,
    indikator: String,
    satuan: String,
}

/// Isian di Aerarium yang tidak sama dengan isi file.
#[derive(Debug, Serialize, PartialEq)]
pub struct Perbedaan {
    pub kode: String,
    pub kolom: String,
    pub lama: String,
    pub baru: String,
}

#[derive(Debug, Default, Serialize)]
pub struct HasilImpor {
    pub program_baru: usize,
    pub kegiatan_baru: usize,
    pub sub_kegiatan_baru: usize,
    /// Sub kegiatan lama yang kinerja, indikator, atau satuannya tadinya kosong.
    pub dilengkapi: usize,
    pub sama: usize,
    pub perbedaan: Vec<Perbedaan>,
}

/// Hitung akibat impor tanpa mengubah database.
pub fn periksa(conn: &Connection, tahun: i64, path: &str) -> Result<HasilImpor, String> {
    let baris = baca_file(path)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    // tx tidak di-commit, jadi semuanya dibatalkan saat keluar dari fungsi
    terapkan(&tx, tahun, &baris, false)
}

/// Data yang sudah ada tidak pernah dihapus atau berganti id. Isian yang berbeda
/// dari file hanya ditimpa bila `timpa` true, dan hanya untuk `tahun` (lihat `nama_tahun`).
pub fn impor(conn: &Connection, tahun: i64, path: &str, timpa: bool) -> Result<HasilImpor, String> {
    let baris = baca_file(path)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let hasil = terapkan(&tx, tahun, &baris, timpa)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

/// Bidang urusan yang nomenklaturnya tersedia di aplikasi. Yang lain diimpor dari SIPD.
const BIDANG_BAWAAN: &str = "2.13";
const KATALOG_BAWAAN: &str = include_str!("../data/nomenklatur-2.13.csv");
/// Dicatat di `PRAGMA user_version`: 1 = nomenklatur, 2 = ditambah kode rekening.
const VERSI_KATALOG: i64 = 2;

/// Isi Master Data dengan nama rekening bawaan, sekali per database. Isian yang sudah ada tidak
/// ditimpa, dan yang kemudian dihapus tidak kembali. Nomenklatur di database baru menunggu
/// Profil OPD; di sini hanya database lama yang sudah memakainya yang dilengkapi.
pub fn pasang_katalog_bawaan(conn: &mut Connection) -> rusqlite::Result<()> {
    let terpasang = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if terpasang(conn)? >= VERSI_KATALOG {
        return Ok(());
    }
    // Beberapa perintah bisa membuka database bersamaan saat aplikasi dimulai
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let versi = terpasang(&tx)?;
    if versi >= VERSI_KATALOG {
        return Ok(());
    }
    if versi < 1 && ada_bidang(&tx, BIDANG_BAWAAN)? {
        let baris = baca_csv(KATALOG_BAWAAN).expect("katalog bawaan harus sah");
        terapkan_sql(&tx, nama_tahun::SEMUA, &baris, false)?;
    }
    super::rekening::pasang_katalog(&tx)?;
    tx.pragma_update(None, "user_version", VERSI_KATALOG)?;
    tx.commit()
}

fn ada_bidang(conn: &Connection, bidang: &str) -> rusqlite::Result<bool> {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM master_program WHERE kode LIKE ?1 || '.%')", [bidang], |r| r.get(0))
}

/// Pasang nomenklatur bawaan untuk bidang urusan ini, bila tersedia dan belum ada di Master Data.
pub(super) fn pasang_nomenklatur_bawaan(conn: &Connection, bidang: &str) -> Result<(), String> {
    if bidang != BIDANG_BAWAAN || ada_bidang(conn, bidang).map_err(|e| e.to_string())? {
        return Ok(());
    }
    terapkan(conn, nama_tahun::SEMUA, &baca_csv(KATALOG_BAWAAN)?, false).map(|_| ())
}

fn baca_file(path: &str) -> Result<Vec<Baris>, String> {
    baca_csv(&baca_teks(path)?)
}

pub(super) fn baca_teks(path: &str) -> Result<String, String> {
    let isi = std::fs::read(path).map_err(|e| format!("File tidak bisa dibaca: {e}"))?;
    String::from_utf8(isi).map_err(|_| "File harus CSV dengan pengodean UTF-8".to_string())
}

pub(super) fn pembaca_csv(teks: &str) -> csv::Reader<&[u8]> {
    let teks = teks.trim_start_matches('\u{feff}');
    // Excel berbahasa Indonesia menyimpan CSV dengan titik koma
    let pemisah = if teks.matches(';').count() > teks.matches(',').count() { b';' } else { b',' };
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(pemisah)
        .from_reader(teks.as_bytes())
}

fn baca_csv(teks: &str) -> Result<Vec<Baris>, String> {
    let mut hasil: Vec<Baris> = Vec::new();
    for rekaman in pembaca_csv(teks).records() {
        let rekaman = rekaman.map_err(|e| format!("CSV tidak bisa dibaca: {e}"))?;
        let nomor = rekaman.position().map_or(0, |p| p.line());
        let sel = |i: usize| rapikan(rekaman.get(i).unwrap_or(""));
        // Baris judul dan kepala tabel tidak diawali angka urusan
        if !semua_angka(&sel(0)) || sel(2).is_empty() {
            continue;
        }
        let (program, kegiatan, sub) = (sel(2), sel(3), sel(4));
        let kegiatan_utuh = kegiatan.is_empty()
            || kegiatan.split_once('.').is_some_and(|(a, b)| semua_angka(a) && semua_angka(b) && b.len() == 2);
        if !semua_angka(&sel(1)) || !semua_angka(&program) || program.len() != 2 || !kegiatan_utuh
            || !(sub.is_empty() || (semua_angka(&sub) && sub.len() == 4))
            || (kegiatan.is_empty() && !sub.is_empty())
        {
            return Err(format!(
                "Kode di baris {nomor} tidak lengkap. Contoh yang benar: 2, 13, 01, 2.01, 0001. \
                 Angka nol di depan bisa hilang bila file disimpan ulang lewat Excel."
            ));
        }
        let uraian = sel(5);
        if uraian.is_empty() {
            return Err(format!("Uraian di baris {nomor} kosong"));
        }

        let mut kode = format!("{}.{}.{}", sel(0), sel(1), program);
        let mut tingkat = Tingkat::Program;
        for (bagian, t) in [(&kegiatan, Tingkat::Kegiatan), (&sub, Tingkat::SubKegiatan)] {
            if !bagian.is_empty() {
                kode = format!("{kode}.{bagian}");
                tingkat = t;
            }
        }
        if hasil.iter().any(|b| b.kode == kode) {
            return Err(format!("Kode {kode} muncul lebih dari sekali (baris {nomor})"));
        }
        let induk = match tingkat {
            Tingkat::Program => None,
            Tingkat::Kegiatan => kode.strip_suffix(&format!(".{kegiatan}")),
            Tingkat::SubKegiatan => kode.strip_suffix(&format!(".{sub}")),
        };
        if induk.is_some_and(|i| !hasil.iter().any(|b| b.kode == i)) {
            return Err(format!("Induk dari kode {kode} tidak ada sebelum baris {nomor}"));
        }
        hasil.push(Baris { tingkat, kode, uraian, kinerja: sel(6), indikator: sel(7), satuan: sel(8) });
    }
    if !hasil.iter().any(|b| b.tingkat == Tingkat::SubKegiatan) {
        return Err("Tidak ada sub kegiatan yang dikenali di file ini".into());
    }
    Ok(hasil)
}

/// `X.XX.01.2.01.0001` menjadi bidang urusan `X.XX`, program `01`, kegiatan `2.01`, sub `0001`.
pub(super) fn uraikan_kode(kode: &str) -> Option<(String, String, String, String)> {
    let b: Vec<&str> = kode.split('.').collect();
    let [urusan, bidang, program, kewenangan, kegiatan, sub] = b[..] else { return None };
    let umum = (urusan, bidang) == ("X", "XX");
    ((umum || (semua_angka(urusan) && semua_angka(bidang)))
        && [(program, 2), (kewenangan, 1), (kegiatan, 2), (sub, 4)].iter().all(|(s, n)| semua_angka(s) && s.len() == *n))
    .then(|| (format!("{urusan}.{bidang}"), program.into(), format!("{kewenangan}.{kegiatan}"), sub.into()))
}

/// Terapkan sub kegiatan dari Excel SIPD. Isi tiap baris: kode, sub kegiatan, program, kegiatan,
/// kinerja, indikator, satuan. Program dan kegiatan tidak punya baris sendiri di sana.
pub(super) fn impor_baris_sipd(conn: &Connection, tahun: i64, sub: &[&[String]], timpa: bool) -> Result<HasilImpor, String> {
    let mut baris: Vec<Baris> = Vec::new();
    let mut sudah = HashSet::new();
    let mut bidang_dinas = None;
    for b in sub {
        let (mut bidang, program, kegiatan, kode_sub) = uraikan_kode(&b[0]).ok_or_else(|| format!("Kode {} tidak dikenali", b[0]))?;
        // Program penunjang berlaku untuk semua urusan, jadi SIPD menulisnya X.XX
        if bidang == "X.XX" {
            if bidang_dinas.is_none() {
                bidang_dinas = Some(cari_bidang_dinas(conn)?);
            }
            bidang = bidang_dinas.clone().unwrap_or_default();
        }
        let kode_program = format!("{bidang}.{program}");
        let kode_kegiatan = format!("{kode_program}.{kegiatan}");
        let kode = format!("{kode_kegiatan}.{kode_sub}");
        for (tingkat, kode, uraian) in [
            (Tingkat::Program, kode_program, &b[2]), (Tingkat::Kegiatan, kode_kegiatan, &b[3]), (Tingkat::SubKegiatan, kode, &b[1]),
        ] {
            if !sudah.insert(kode.clone()) {
                continue;
            }
            let isian = |i: usize| if tingkat == Tingkat::SubKegiatan { b[i].clone() } else { String::new() };
            baris.push(Baris { tingkat, kode, uraian: uraian.clone(), kinerja: isian(4), indikator: isian(5), satuan: isian(6) });
        }
    }
    // Induk harus tepat sebelum anaknya, sedangkan urutan baris di Excel tidak dijamin
    baris.sort_by(|a, b| a.kode.cmp(&b.kode));
    terapkan(conn, tahun, &baris, timpa)
}

/// Bidang urusan dinas ini, misalnya `2.13`. Tidak ditebak dari Master Data, karena isinya bisa
/// milik bidang urusan lain dan program penunjangnya akan masuk ke sana.
fn cari_bidang_dinas(conn: &Connection) -> Result<String, String> {
    super::profil::baca(conn)?.map(|p| p.bidang_urusan).ok_or_else(|| {
        "Program penunjang di berkas ini berkode X.XX. Isi bidang urusan di Profil OPD (Master Data) dulu, lalu impor lagi".to_string()
    })
}

fn semua_angka(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn rapikan(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Kode tanpa nol di depan: `2.13.01.2.01.01` dan `2.13.01.2.01.0001` dianggap sama.
pub(super) fn kunci_kode(kode: &str) -> String {
    kode.trim().split('.').map(|b| b.trim().trim_start_matches('0')).collect::<Vec<_>>().join(".")
}

/// Tanpa spasi dan huruf besar: SIPD menulis `DPA- SKPD` dan `DPA-SKPD` untuk hal yang sama.
pub(super) fn kunci_uraian(uraian: &str) -> String {
    uraian.split_whitespace().collect::<String>().to_lowercase()
}

struct Lama {
    id: i64,
    kode: String,
    uraian: String,
    /// Dianggarkan di tahun lain
    tahun_lain: bool,
}

/// Cari padanan baris file: dari kode, lalu dari uraian. Kegiatan otonomi khusus (3.01) bisa
/// bernama sama dengan kegiatan biasa (2.01), jadi yang kodenya juga ada di file (`di_file`) atau
/// berbeda kewenangan tidak dicocokkan lewat uraian. Begitu pula yang dianggarkan di tahun lain:
/// kodenya berlaku untuk semua tahun, jadi kode baru dicatat sebagai baris baru.
fn cari<'a>(daftar: &'a [Lama], baris: &Baris, di_file: &HashSet<String>) -> Option<&'a Lama> {
    let (kode, uraian) = (kunci_kode(&baris.kode), kunci_uraian(&baris.uraian));
    let kewenangan = |kode: &str| kode.split('.').nth(3).map(String::from);
    daftar.iter().find(|l| kunci_kode(&l.kode) == kode).or_else(|| {
        daftar.iter().find(|l| {
            let lama = kunci_kode(&l.kode);
            kunci_uraian(&l.uraian) == uraian
                && !l.tahun_lain
                && !di_file.contains(&lama)
                && kewenangan(&lama).is_none_or(|k| Some(k) == kewenangan(&kode))
        })
    })
}

/// Isi tabel master di bawah `induk`, dengan uraian menurut `tahun`. Bila ada yang ganda,
/// didahulukan sub kegiatan yang sudah dipakai di anggaran.
fn daftar_lama(conn: &Connection, tabel: &str, tahun: i64, induk: i64) -> rusqlite::Result<Vec<Lama>> {
    let (saring, cakupan) = match tabel {
        "master_program" => ("?2 = ?2", "k.master_program_id = m.id"),
        "master_kegiatan" => ("m.master_program_id = ?2", "k.id = m.id"),
        _ => ("m.master_kegiatan_id = ?2", "s.id = m.id"),
    };
    let dipakai = format!(
        "SELECT 1 FROM anggaran_sub_kegiatan ask JOIN master_sub_kegiatan s ON s.id = ask.master_sub_kegiatan_id
         JOIN master_kegiatan k ON k.id = s.master_kegiatan_id JOIN anggaran a ON a.id = ask.anggaran_id
         JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE {cakupan}"
    );
    let urut = if tabel == "master_sub_kegiatan" { format!("EXISTS ({dipakai}) DESC, m.id") } else { "m.id".into() };
    let mut stmt = conn.prepare(&format!(
        "SELECT m.id, m.kode, {}, ?1 <> 0 AND EXISTS ({dipakai} AND t.tahun <> ?1) FROM {tabel} m WHERE {saring} ORDER BY {urut}",
        nama_tahun::uraian(tabel, "m", "?1")
    ))?;
    let baris = stmt.query_map([tahun, induk], |r| {
        Ok(Lama { id: r.get(0)?, kode: r.get(1)?, uraian: r.get(2)?, tahun_lain: r.get(3)? })
    })?;
    baris.collect()
}

fn terapkan(conn: &Connection, tahun: i64, baris: &[Baris], timpa: bool) -> Result<HasilImpor, String> {
    terapkan_sql(conn, tahun, baris, timpa).map_err(|e| e.to_string())
}

fn terapkan_sql(conn: &Connection, tahun: i64, baris: &[Baris], timpa: bool) -> rusqlite::Result<HasilImpor> {
    let mut hasil = HasilImpor::default();
    let (mut program_id, mut kegiatan_id) = (0, 0);
    let di_file: HashSet<String> = baris.iter().map(|b| kunci_kode(&b.kode)).collect();

    for b in baris {
        let (tabel, kolom_induk, induk) = match b.tingkat {
            Tingkat::Program => ("master_program", None, 0),
            Tingkat::Kegiatan => ("master_kegiatan", Some("master_program_id"), program_id),
            Tingkat::SubKegiatan => ("master_sub_kegiatan", Some("master_kegiatan_id"), kegiatan_id),
        };
        let daftar = daftar_lama(conn, tabel, tahun, induk)?;

        let id = match cari(&daftar, b, &di_file) {
            Some(lama) => {
                cocokkan(conn, tabel, tahun, lama, b, timpa, &mut hasil)?;
                lama.id
            }
            None => {
                match kolom_induk {
                    None => conn.execute(
                        &format!("INSERT INTO {tabel} (kode, uraian) VALUES (?1, ?2)"),
                        params![b.kode, b.uraian],
                    )?,
                    Some(kolom) => conn.execute(
                        &format!("INSERT INTO {tabel} (kode, uraian, {kolom}) VALUES (?1, ?2, ?3)"),
                        params![b.kode, b.uraian, induk],
                    )?,
                };
                let id = conn.last_insert_rowid();
                match b.tingkat {
                    Tingkat::Program => hasil.program_baru += 1,
                    Tingkat::Kegiatan => hasil.kegiatan_baru += 1,
                    Tingkat::SubKegiatan => {
                        hasil.sub_kegiatan_baru += 1;
                        conn.execute(
                            "UPDATE master_sub_kegiatan SET kinerja = NULLIF(?1, ''),
                                indikator = NULLIF(?2, ''), satuan = NULLIF(?3, '') WHERE id = ?4",
                            params![b.kinerja, b.indikator, b.satuan, id],
                        )?;
                    }
                }
                id
            }
        };
        match b.tingkat {
            Tingkat::Program => program_id = id,
            Tingkat::Kegiatan => kegiatan_id = id,
            Tingkat::SubKegiatan => {}
        }
    }
    Ok(hasil)
}

fn cocokkan(
    conn: &Connection, tabel: &str, tahun: i64, lama: &Lama, b: &Baris, timpa: bool, hasil: &mut HasilImpor,
) -> rusqlite::Result<()> {
    let jumlah_awal = hasil.perbedaan.len();
    let mut beda = |kolom: &str, nilai_lama: &str, nilai_baru: &str| -> rusqlite::Result<()> {
        hasil.perbedaan.push(Perbedaan {
            kode: b.kode.clone(), kolom: kolom.into(), lama: nilai_lama.into(), baru: nilai_baru.into(),
        });
        if timpa && kolom == "kode" {
            conn.execute(&format!("UPDATE {tabel} SET kode = ?1 WHERE id = ?2"), params![nilai_baru, lama.id])?;
        } else if timpa {
            nama_tahun::ubah(conn, tabel, lama.id, tahun, kolom, nilai_baru)?;
        }
        Ok(())
    };
    if lama.kode.trim() != b.kode {
        beda("kode", &lama.kode, &b.kode)?;
    }
    let uraian_sama = kunci_uraian(&lama.uraian) == kunci_uraian(&b.uraian);
    if !uraian_sama {
        beda("uraian", &lama.uraian, &b.uraian)?;
    }
    if b.tingkat != Tingkat::SubKegiatan {
        return Ok(());
    }

    let mut dilengkapi = false;
    // Uraian berbeda bisa berarti sub kegiatan lain dengan kode yang sama, jadi
    // kinerjanya tidak diisikan sebelum pengguna memilih mengikuti file.
    if uraian_sama || timpa {
        for (kolom, baru) in [("kinerja", &b.kinerja), ("indikator", &b.indikator), ("satuan", &b.satuan)] {
            if baru.is_empty() {
                continue;
            }
            let isi: String = conn.query_row(
                &format!("SELECT COALESCE({}, '') FROM master_sub_kegiatan m WHERE m.id = ?1", nama_tahun::isian_sub("m", kolom, "?2")),
                [lama.id, tahun], |r| r.get(0),
            )?;
            if isi.trim().is_empty() {
                nama_tahun::ubah(conn, tabel, lama.id, tahun, kolom, baru)?;
                dilengkapi = true;
            } else if kunci_uraian(&isi) != kunci_uraian(baru) {
                beda(kolom, &isi, baru)?;
            }
        }
    }
    if dilengkapi {
        hasil.dilengkapi += 1;
    } else if hasil.perbedaan.len() == jumlah_awal {
        hasil.sama += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "\u{feff},,,,,,,,,\nDINAS CONTOH,,,,,,,,,\nKODE,,,,,\"NOMENKLATUR\n\",KINERJA,INDIKATOR,SATUAN,KETERANGAN\n\
        URUSAN,\"BIDANG\nURUSAN\",PROGRAM,KEGIATAN,\"SUB\nKEGIATAN\",,,,,\n\
        2,13,01,,,PROGRAM PENUNJANG,,,,\n\
        2,13,01,2.01,,\"Perencanaan, Penganggaran\",,,,\n\
        2,13,01,2.01,0001,Penyusunan Dokumen,Tersusunnya Dokumen,Jumlah Dokumen,Dokumen,\n\
        2,13,01,2.01,0002,Penyusunan RKA,Tersedianya RKA,Jumlah RKA,Laporan,\n";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn
    }

    fn jalankan(conn: &Connection, csv: &str, timpa: bool) -> HasilImpor {
        terapkan(conn, nama_tahun::SEMUA, &baca_csv(csv).unwrap(), timpa).unwrap()
    }

    fn sub(conn: &Connection, id: i64) -> (String, String, Option<String>, Option<String>, Option<String>) {
        conn.query_row(
            "SELECT kode, uraian, kinerja, indikator, satuan FROM master_sub_kegiatan WHERE id = ?1", [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        ).unwrap()
    }

    /// Kode lama dua angka, satu sub kegiatan sudah dipakai di anggaran.
    fn isi_lama(conn: &Connection) {
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2026);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (7, '2.13.01', 'Program Penunjang');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (8, 7, '2.13.01.2.01', 'Perencanaan, Penganggaran');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
                (9, 8, '2.13.01.2.01.01', 'Penyusunan Dokumen'), (10, 8, '2.13.01.2.01.0002', 'Nama lain');
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu, keluaran) VALUES (1, 1, 9, 500, 'isian saya');
        ").unwrap();
    }

    #[test]
    fn katalog_bawaan_dipasang_sekali_tanpa_menimpa() {
        let mut conn = db();
        isi_lama(&conn);
        let hitung = |c: &Connection| c.query_row("SELECT COUNT(*) FROM master_sub_kegiatan", [], |r| r.get::<_, i64>(0)).unwrap();
        pasang_katalog_bawaan(&mut conn).unwrap();
        assert_eq!(hitung(&conn), 115);
        assert_eq!(sub(&conn, 10).1, "Nama lain");
        let program: i64 = conn.query_row("SELECT COUNT(*) FROM master_program", [], |r| r.get(0)).unwrap();
        assert_eq!(program, 5);

        conn.execute("DELETE FROM master_sub_kegiatan WHERE kode = '2.13.05.2.01.0009'", []).unwrap();
        pasang_katalog_bawaan(&mut conn).unwrap();
        assert_eq!(hitung(&conn), 114);
    }

    #[test]
    fn database_kosong_terisi_dan_impor_ulang_tidak_menggandakan() {
        let conn = db();
        let h = jalankan(&conn, CSV, false);
        assert_eq!((h.program_baru, h.kegiatan_baru, h.sub_kegiatan_baru), (1, 1, 2));
        assert_eq!(sub(&conn, 1), (
            "2.13.01.2.01.0001".into(), "Penyusunan Dokumen".into(), Some("Tersusunnya Dokumen".into()),
            Some("Jumlah Dokumen".into()), Some("Dokumen".into()),
        ));
        let h = jalankan(&conn, CSV, false);
        assert_eq!((h.program_baru, h.kegiatan_baru, h.sub_kegiatan_baru, h.sama), (0, 0, 0, 2));
        assert!(h.perbedaan.is_empty());
    }

    #[test]
    fn data_lama_dilengkapi_tanpa_ditimpa() {
        let conn = db();
        isi_lama(&conn);
        let h = jalankan(&conn, CSV, false);
        assert_eq!((h.program_baru, h.kegiatan_baru, h.sub_kegiatan_baru, h.dilengkapi), (0, 0, 0, 1));
        let kolom: Vec<_> = h.perbedaan.iter().map(|p| p.kolom.as_str()).collect();
        assert_eq!(kolom, ["kode", "uraian"]);
        let s = sub(&conn, 9);
        assert_eq!((s.0.as_str(), s.4.as_deref()), ("2.13.01.2.01.01", Some("Dokumen")));
        let s = sub(&conn, 10);
        assert_eq!((s.1.as_str(), s.4), ("Nama lain", None));
    }

    #[test]
    fn timpa_mengikuti_file_tanpa_mengubah_anggaran() {
        let conn = db();
        isi_lama(&conn);
        jalankan(&conn, CSV, true);
        assert_eq!(sub(&conn, 9).0, "2.13.01.2.01.0001");
        let s = sub(&conn, 10);
        assert_eq!((s.1.as_str(), s.4.as_deref()), ("Penyusunan RKA", Some("Laporan")));
        let ask: (i64, f64, String) = conn.query_row(
            "SELECT master_sub_kegiatan_id, pagu, keluaran FROM anggaran_sub_kegiatan", [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).unwrap();
        assert_eq!(ask, (9, 500.0, "isian saya".into()));
        assert!(jalankan(&conn, CSV, false).perbedaan.is_empty());
    }

    #[test]
    fn satuan_yang_sudah_dikoreksi_tidak_ditimpa() {
        let conn = db();
        jalankan(&conn, CSV, false);
        conn.execute("UPDATE master_sub_kegiatan SET satuan = 'Paket' WHERE id = 1", []).unwrap();
        let h = jalankan(&conn, CSV, false);
        assert_eq!(h.perbedaan, [Perbedaan {
            kode: "2.13.01.2.01.0001".into(), kolom: "satuan".into(), lama: "Paket".into(), baru: "Dokumen".into(),
        }]);
        assert_eq!(sub(&conn, 1).4.as_deref(), Some("Paket"));
    }

    #[test]
    fn periksa_tidak_mengubah_database() {
        let conn = db();
        let path = std::env::temp_dir().join(format!("nomenklatur-{}.csv", std::process::id()));
        std::fs::write(&path, CSV).unwrap();
        let h = periksa(&conn, nama_tahun::SEMUA, path.to_str().unwrap()).unwrap();
        assert_eq!(h.sub_kegiatan_baru, 2);
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM master_program", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        impor(&conn, nama_tahun::SEMUA, path.to_str().unwrap(), false).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM master_sub_kegiatan", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn titik_koma_diterima_dan_kode_rusak_ditolak() {
        assert_eq!(baca_csv("2;13;01;;;P;;;\n2;13;01;2.01;;K;;;\n2;13;01;2.01;0001;S;a, b;c;d\n").unwrap().len(), 3);
        for rusak in [
            "2,13,1,,,P,,,\n",
            "2,13,01,,,P,,,\n2,13,01,2.1,,K,,,\n",
            "2,13,01,,,P,,,\n2,13,01,2.01,,K,,,\n2,13,01,2.01,1,S,a,b,c\n",
            "2,13,01,2.01,0001,S,a,b,c\n",
            "nama,harga\n",
        ] {
            assert!(baca_csv(rusak).is_err(), "{rusak}");
        }
    }
}
