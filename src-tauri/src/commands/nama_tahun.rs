//! Nama program, kegiatan, sub kegiatan, dan rekening menurut tahun, beserta kinerja, indikator,
//! dan satuan sub kegiatan.
//!
//! Tabel master menyimpan nama awalnya. Perubahan sesudah itu dicatat di `nama_tahun` untuk tahun
//! yang sedang dikerjakan, dan berlaku sampai ada catatan di tahun berikutnya. Id dan kodenya
//! tetap satu untuk semua tahun, jadi rincian antar tahun masih bisa disalin dan dibandingkan.
//!
//! Mengubah satu tahun tidak mengubah tahun lain yang sudah ada: tahun sesudahnya yang belum
//! punya catatan dibekukan dulu dengan nama yang dipakainya saat itu.

use rusqlite::{params, Connection, OptionalExtension, Result};

use super::rekening::belum_bernama;

/// Belum ada tahun anggaran sama sekali, atau perubahan yang memang berlaku untuk semua tahun
pub const SEMUA: i64 = 0;

/// Tahun dari anggaran `?1`, untuk dipakai di `kolom` dan `uraian`
pub const TAHUN_ANGGARAN: &str = "(SELECT t_nt.tahun FROM anggaran a_nt
    JOIN tahun_anggaran t_nt ON t_nt.id = a_nt.tahun_anggaran_id WHERE a_nt.id = ?1)";

/// SQL uraian baris `alias` dari tabel master `tabel` menurut `tahun` (juga SQL)
pub fn uraian(tabel: &str, alias: &str, tahun: &str) -> String {
    format!("COALESCE({}, {alias}.uraian)", catatan(tabel, alias, "uraian", tahun))
}

/// Seperti `uraian`, untuk kinerja, indikator, atau satuan sub kegiatan. NULL bila kosong.
pub fn isian_sub(alias: &str, kolom: &str, tahun: &str) -> String {
    format!("NULLIF(COALESCE({}, {alias}.{kolom}), '')", catatan("master_sub_kegiatan", alias, kolom, tahun))
}

fn catatan(tabel: &str, alias: &str, kolom: &str, tahun: &str) -> String {
    format!(
        "(SELECT nt.{kolom} FROM nama_tahun nt WHERE nt.jenis = '{tabel}' AND nt.master_id = {alias}.id
          AND nt.tahun <= {tahun} ORDER BY nt.tahun DESC LIMIT 1)"
    )
}

/// Tahun yang sedang dikerjakan. Tanpa tahun aktif dipakai yang terbaru.
pub fn tahun_aktif(conn: &Connection) -> Result<i64> {
    conn.query_row("SELECT tahun FROM tahun_anggaran ORDER BY aktif DESC, tahun DESC LIMIT 1", [], |r| r.get(0))
        .optional()
        .map(|t| t.unwrap_or(SEMUA))
}

pub fn dari_tahun_id(conn: &Connection, tahun_anggaran_id: i64) -> Result<i64> {
    conn.query_row("SELECT tahun FROM tahun_anggaran WHERE id = ?1", [tahun_anggaran_id], |r| r.get(0))
        .optional()
        .map(|t| t.unwrap_or(SEMUA))
}

pub fn dari_anggaran(conn: &Connection, anggaran_id: i64) -> Result<i64> {
    conn.query_row(&format!("SELECT {TAHUN_ANGGARAN}"), [anggaran_id], |r| r.get::<_, Option<i64>>(0))
        .map(|t| t.unwrap_or(SEMUA))
}

pub fn dari_sub(conn: &Connection, anggaran_sub_kegiatan_id: i64) -> Result<i64> {
    conn.query_row("SELECT anggaran_id FROM anggaran_sub_kegiatan WHERE id = ?1", [anggaran_sub_kegiatan_id], |r| r.get(0))
        .optional()?
        .map_or(Ok(SEMUA), |id| dari_anggaran(conn, id))
}

/// Ganti satu isian untuk `tahun` dan tahun baru sesudahnya. `kolom` adalah uraian, atau
/// kinerja, indikator, dan satuan untuk sub kegiatan. Rekening yang belum bernama dinamai untuk
/// semua tahun, karena tidak ada nama lama yang perlu dijaga.
pub fn ubah(conn: &Connection, tabel: &str, id: i64, tahun: i64, kolom: &str, nilai: &str) -> Result<()> {
    let nilai = nilai.trim();
    let sub = tabel == "master_sub_kegiatan";
    let semua_tahun = tahun == SEMUA || (tabel == "rekening" && {
        let (kode, nama): (String, String) = conn.query_row(
            &format!("SELECT m.kode, {} FROM rekening m WHERE m.id = ?1", uraian(tabel, "m", "?2")),
            params![id, tahun], |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        belum_bernama(&kode, &nama)
    });
    if semua_tahun {
        let isi = if kolom == "uraian" { "?1" } else { "NULLIF(?1, '')" };
        conn.execute(&format!("UPDATE {tabel} SET {kolom} = {isi} WHERE id = ?2"), params![nilai, id])?;
        return Ok(());
    }

    // Isi yang berlaku di ?2, dicatat sebagai milik ?3
    let isian = |kolom: &str| if sub { format!("COALESCE({}, '')", isian_sub("m", kolom, "?2")) } else { "''".into() };
    let salin = format!(
        "INSERT OR IGNORE INTO nama_tahun (jenis, master_id, tahun, uraian, kinerja, indikator, satuan)
         SELECT '{tabel}', m.id, ?3, {}, {}, {}, {} FROM {tabel} m WHERE m.id = ?1",
        uraian(tabel, "m", "?2"), isian("kinerja"), isian("indikator"), isian("satuan"),
    );
    let berikutnya: Option<i64> =
        conn.query_row("SELECT MIN(tahun) FROM tahun_anggaran WHERE tahun > ?1", [tahun], |r| r.get(0))?;
    if let Some(berikutnya) = berikutnya {
        // Yang berlaku di sana bisa berasal dari tahun di antaranya yang sudah dihapus
        conn.execute(&salin, params![id, berikutnya, berikutnya])?;
    }
    conn.execute(&salin, params![id, tahun, tahun])?;
    conn.execute(
        &format!("UPDATE nama_tahun SET {kolom} = ?1 WHERE jenis = '{tabel}' AND master_id = ?2 AND tahun = ?3"),
        params![nilai, id, tahun],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{jalur, kegiatan, nomenklatur, rekening, ruang_kerja, tahun_anggaran};

    const SUB: &str = "master_sub_kegiatan";
    const ATK: &str = "5.1.02.01.001.00024";

    /// 2027 dan 2028 memakai sub kegiatan dan rekening yang sama; 2028 yang aktif
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        rekening::pasang_katalog(&conn).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2027, 0), (2, 2028, 1);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1), (2, 2);
             INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.99.01', 'Program lama');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '2.99.01.2.01', 'Kegiatan lama');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian, indikator) VALUES
                (1, 1, '2.99.01.2.01.0001', 'Sub lama', 'Indikator lama');
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id) VALUES (1, 1, 1), (2, 2, 1);
             INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id)
                SELECT a.id, r.id FROM anggaran_sub_kegiatan a JOIN rekening r ON r.kode = '{ATK}';"
        ))
        .unwrap();
        conn
    }

    fn sub(conn: &Connection, tahun: i64) -> (String, Option<String>) {
        let s = kegiatan::get_master_sub_kegiatan(conn, tahun, 1).unwrap().remove(0);
        (s.uraian, s.indikator)
    }

    fn nama(conn: &Connection, tahun: i64) -> String {
        sub(conn, tahun).0
    }

    #[test]
    fn impor_2028_tidak_mengubah_2027() {
        let conn = db();
        let path = std::env::temp_dir().join(format!("aerarium-nama-tahun-{}.csv", std::process::id()));
        std::fs::write(&path, "2,99,01,,,Program baru,,,\n2,99,01,2.01,,Kegiatan baru,,,\n\
            2,99,01,2.01,0001,Sub baru,Kinerja baru,Indikator baru,Dokumen\n").unwrap();
        let hasil = nomenklatur::impor(&conn, 2028, path.to_str().unwrap(), true).unwrap();
        let ulang = nomenklatur::periksa(&conn, 2028, path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((hasil.sub_kegiatan_baru, hasil.perbedaan.len()), (0, 4));
        assert_eq!((ulang.sama, ulang.perbedaan.len()), (1, 0));

        let atk: i64 = conn.query_row("SELECT id FROM rekening WHERE kode = ?1", [ATK], |r| r.get(0)).unwrap();
        ubah(&conn, "rekening", atk, 2028, "uraian", "ATK baru").unwrap();

        assert_eq!(sub(&conn, 2027), ("Sub lama".into(), Some("Indikator lama".into())));
        assert_eq!(sub(&conn, 2028), ("Sub baru".into(), Some("Indikator baru".into())));
        for (anggaran, tahun, akhiran) in [(1, 2027, "lama"), (2, 2028, "baru")] {
            let isi = ruang_kerja::baca_isi(&conn, anggaran).unwrap();
            assert_eq!(isi.sub_kegiatan[0].uraian, format!("Sub {akhiran}"));
            assert_eq!(isi.sub_kegiatan[0].rekening[0].uraian == "ATK baru", tahun == 2028);
            assert_eq!(kegiatan::get_ringkasan_sub_kegiatan(&conn, anggaran).unwrap()[0].uraian, format!("Sub {akhiran}"));
            let j = jalur::baca(&conn, tahun).unwrap();
            assert_eq!(j.program["2.99.1"], format!("Program {akhiran}"));
            assert_eq!(j.kegiatan["2.99.1.2.1"], format!("Kegiatan {akhiran}"));
            let kamus = rekening::Kamus::muat(&conn, tahun).unwrap();
            assert_eq!(kamus.nama(ATK) == Some("ATK baru"), tahun == 2028);
        }
        assert_eq!(rekening::cari_belanja(&conn, 2028, "atk baru").unwrap().len(), 1);
        assert!(rekening::cari_belanja(&conn, 2027, "atk baru").unwrap().is_empty());
    }

    #[test]
    fn tahun_lama_yang_diubah_tidak_terbawa_ke_tahun_sesudahnya() {
        let conn = db();
        ubah(&conn, SUB, 1, 2027, "uraian", "Diperbaiki").unwrap();
        assert_eq!((nama(&conn, 2027), nama(&conn, 2028)), ("Diperbaiki".into(), "Sub lama".into()));
        // Tahun baru mengikuti tahun terakhir sebelum dia
        ubah(&conn, SUB, 1, 2028, "uraian", "Sub 2028").unwrap();
        conn.execute("INSERT INTO tahun_anggaran (id, tahun) VALUES (3, 2029)", []).unwrap();
        assert_eq!(nama(&conn, 2029), "Sub 2028");
        // Tahun kosong yang dihapus tidak mengubah tahun sesudahnya, dan catatannya hilang bila terakhir
        ubah(&conn, SUB, 1, 2029, "uraian", "Sub 2029").unwrap();
        tahun_anggaran::hapus(&conn, 3).unwrap();
        conn.execute("INSERT INTO tahun_anggaran (id, tahun) VALUES (4, 2029)", []).unwrap();
        assert_eq!(nama(&conn, 2029), "Sub 2028");
    }

    #[test]
    fn isian_yang_dikosongkan_tidak_kembali_ke_isi_lama() {
        let conn = db();
        kegiatan::update_kinerja_sub_kegiatan(&conn, 2028, 1, "", " ", "Dokumen").unwrap();
        assert_eq!(sub(&conn, 2028), ("Sub lama".into(), None));
        assert_eq!(sub(&conn, 2027).1.as_deref(), Some("Indikator lama"));
    }

    #[test]
    fn rekening_tanpa_nama_dinamai_untuk_semua_tahun() {
        let conn = db();
        conn.execute("INSERT INTO rekening (id, kode, uraian, level) VALUES (9001, '5.9.9', '5.9.9', 3)", []).unwrap();
        ubah(&conn, "rekening", 9001, 2028, "uraian", "Belanja Uji").unwrap();
        for tahun in [2027, 2028] {
            assert_eq!(rekening::Kamus::muat(&conn, tahun).unwrap().nama("5.9.9"), Some("Belanja Uji"));
        }
    }

    #[test]
    fn kode_yang_berganti_dicatat_baru_bila_dipakai_tahun_lain() {
        let conn = db();
        let path = std::env::temp_dir().join(format!("aerarium-kode-tahun-{}.csv", std::process::id()));
        std::fs::write(&path, "2,99,01,,,Program lama,,,\n2,99,01,2.01,,Kegiatan lama,,,\n\
            2,99,01,2.01,0007,Sub lama,,Indikator baru,Dokumen\n").unwrap();
        let hasil = nomenklatur::impor(&conn, 2028, path.to_str().unwrap(), true).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((hasil.sub_kegiatan_baru, hasil.perbedaan.len()), (1, 0));
        let kode: String = conn.query_row("SELECT kode FROM master_sub_kegiatan WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(kode, "2.99.01.2.01.0001");
    }

    #[test]
    fn hapus_master_ikut_menghapus_catatannya() {
        let conn = db();
        ubah(&conn, "rekening", 1, 2028, "uraian", "Nama 2028").unwrap();
        conn.execute("DELETE FROM rincian_rekening", []).unwrap();
        conn.execute("DELETE FROM rekening WHERE id = 1", []).unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM nama_tahun", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn database_versi_36_isinya_tetap() {
        let conn = db();
        conn.execute_batch(
            "DROP TRIGGER hapus_nama_program; DROP TRIGGER hapus_nama_kegiatan; DROP TRIGGER hapus_nama_sub_kegiatan;
             DROP TRIGGER hapus_nama_rekening; DROP TABLE nama_tahun; DELETE FROM migrasi WHERE versi = 37;",
        )
        .unwrap();
        let isi = |conn: &Connection| -> Vec<String> {
            ["master_program", "master_kegiatan", SUB, "rekening", "anggaran_sub_kegiatan", "rincian_rekening"]
                .iter()
                .flat_map(|t| {
                    let mut s = conn.prepare(&format!("SELECT * FROM {t} ORDER BY id")).unwrap();
                    let n = s.column_count();
                    s.query_map([], |r| (0..n).map(|i| r.get_ref(i).map(|v| format!("{v:?}"))).collect::<Result<String>>())
                        .unwrap().collect::<Result<Vec<_>>>().unwrap()
                })
                .collect()
        };
        let sebelum = isi(&conn);
        crate::db::siapkan(&conn, None).unwrap();
        assert_eq!(isi(&conn), sebelum);
        assert_eq!((nama(&conn, 2027), nama(&conn, 2028)), ("Sub lama".into(), "Sub lama".into()));
    }
}
