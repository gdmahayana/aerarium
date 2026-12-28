use super::tests::{angka, db_baru, item_baru};
use super::*;
use crate::commands::ancer_ancer::{self as aa, BarisAncer};
use crate::commands::{anggaran, rincian, ruang_kerja as rk};

/// Program P: sub A dan B memakai rekening ATK. Program Q: sub C juga ATK.
fn db_isi() -> Connection {
    let conn = db_baru();
    conn.execute_batch("
        INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2099, 1), (2, 2100, 0);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1), (2, 2);
        INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P'), (2, 'Q', 'Q');
        INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'P1', 'K'), (2, 2, 'Q1', 'K');
        INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'A'), (2, 1, 'B', 'B'), (3, 2, 'C', 'C');
        INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1', 'ATK', 1);
        INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 0), (2, 1, 2, 0), (3, 1, 3, 0);
        INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1), (2, 2, 1), (3, 3, 1);
        INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x');
        INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x');
        INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, koef2, harga, ppn) VALUES
            (1, 1, 'Pulpen', 'bh', 2, 3, 100, 11), (2, 2, 'Map', 'bh', 1, NULL, 200, 0), (3, 3, 'Map', 'bh', 1, NULL, 50, 0);
    ").unwrap();
    aa::set_pakai(&conn, 1, true).unwrap();
    aa::tambah(&conn, 1, &[baris("ATK", 1000.0), baris("Kertas", 500.0)]).unwrap();
    conn
}

fn baris(uraian: &str, pagu: f64) -> BarisAncer {
    BarisAncer { kelompok: None, uraian: uraian.into(), pagu }
}

fn terpakai(conn: &Connection, ancer: i64) -> f64 {
    aa::get(conn, 1).unwrap().belanja.iter().flat_map(|b| &b.item)
        .filter(|i| i.ancer_id == Some(ancer)).map(|i| i.jumlah).sum()
}

#[test]
fn mati_dari_awal_dan_item_baru_tidak_terpengaruh() {
    let conn = db_isi();
    assert!(!aa::get(&conn, 2).unwrap().pakai);
    aa::tandai(&conn, 1, &[1], Some(1)).unwrap();
    aa::set_pakai(&conn, 1, false).unwrap();
    rincian::tambah_rincian_item(&conn, item_baru(1, 10.0)).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM ancer_ancer_item"), 1);
}

#[test]
fn item_ditandai_dijumlah_dan_bisa_dipindah_atau_dilepas() {
    let conn = db_isi();
    aa::tandai(&conn, 1, &[1, 2], Some(1)).unwrap();
    assert!((terpakai(&conn, 1) - 866.0).abs() < 1e-6);
    aa::tandai(&conn, 1, &[2], Some(2)).unwrap();
    assert_eq!(terpakai(&conn, 2), 200.0);
    aa::tandai(&conn, 1, &[1], None).unwrap();
    assert_eq!(terpakai(&conn, 1), 0.0);
    aa::hapus(&conn, 2).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM ancer_ancer_item"), 0);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rincian_item"), 3);
}

#[test]
fn item_baru_mengikuti_rekening_yang_sama_di_sub_yang_terkena() {
    let conn = db_isi();
    aa::set_sub(&conn, 1, &[1, 2]).unwrap();
    aa::tandai(&conn, 1, &[1], Some(1)).unwrap();
    rincian::tambah_rincian_item(&conn, item_baru(2, 10.0)).unwrap(); // sub B
    assert!((terpakai(&conn, 1) - 676.0).abs() < 1e-6);
    rincian::tambah_rincian_item(&conn, item_baru(3, 10.0)).unwrap(); // sub C tidak terkena
    assert!((terpakai(&conn, 1) - 676.0).abs() < 1e-6);
    // Rekeningnya terbagi ke dua ancer-ancer: tidak ditebak
    aa::tandai(&conn, 1, &[2], Some(2)).unwrap();
    rincian::tambah_rincian_item(&conn, item_baru(1, 10.0)).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM ancer_ancer_item"), 3);
}

#[test]
fn penanda_bertahan_melewati_uji_coba_dan_tidak_masuk_rekam() {
    let conn = db_isi();
    let sebelum = rk::rekam(&conn, 1, None).unwrap();
    aa::tandai(&conn, 1, &[1, 2], Some(1)).unwrap();
    assert!(rk::rekam(&conn, 1, None).is_err(), "penanda bukan perubahan anggaran");
    let uji = rk::buat_uji_coba(&conn, 1, "coba", None).unwrap();
    rincian::hapus_rincian_item(&conn, 2).unwrap();
    assert!((terpakai(&conn, 1) - 666.0).abs() < 1e-6);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert!((terpakai(&conn, 1) - 866.0).abs() < 1e-6);
    rk::buang_uji_coba(&conn, uji).unwrap();
    rk::pulihkan_rekam(&conn, sebelum).unwrap();
    assert!((terpakai(&conn, 1) - 866.0).abs() < 1e-6);
}

#[test]
fn tidak_dipakai_lagi_sejak_rka() {
    let conn = db_isi();
    anggaran::update_tahap(&conn, 1, "ppas").unwrap();
    aa::tandai(&conn, 1, &[1], Some(1)).unwrap();
    anggaran::update_tahap(&conn, 1, "rka").unwrap();
    assert!(!aa::get(&conn, 1).unwrap().tahap_awal);
    assert!(aa::tandai(&conn, 1, &[2], Some(1)).is_err());
    assert!(aa::tambah(&conn, 1, &[baris("x", 1.0)]).is_err());
    rincian::tambah_rincian_item(&conn, item_baru(1, 10.0)).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM ancer_ancer_item"), 1);
}

#[test]
fn ancer_ancer_tahun_lain_ditolak() {
    let conn = db_isi();
    aa::tambah(&conn, 2, &[baris("x", 1.0)]).unwrap();
    assert!(aa::tandai(&conn, 1, &[1], Some(3)).is_err());
}

#[test]
fn migrasi_20_tidak_mengubah_anggaran_yang_ada() {
    let conn = db_isi();
    conn.execute_batch("
        DROP TABLE ancer_ancer_item; DROP TABLE ancer_ancer_sub; DROP TABLE ancer_ancer;
        ALTER TABLE anggaran DROP COLUMN pakai_ancer_ancer;
        ALTER TABLE anggaran DROP COLUMN total_ancer_ancer;
        UPDATE anggaran SET catatan = 'tetap';
        DELETE FROM migrasi WHERE versi >= 20;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM anggaran WHERE catatan = 'tetap' AND pakai_ancer_ancer = 0"), 2);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rincian_item"), 3);
    assert!(aa::get(&conn, 1).unwrap().ancer.is_empty());
}

#[test]
fn sub_di_luar_pilihan_tidak_dihitung_tetapi_penandanya_tersimpan() {
    let conn = db_isi();
    aa::tandai(&conn, 1, &[1, 2, 3], Some(1)).unwrap();
    assert!((terpakai(&conn, 1) - 916.0).abs() < 1e-6);
    aa::set_sub(&conn, 1, &[1, 3]).unwrap();
    assert!((terpakai(&conn, 1) - 716.0).abs() < 1e-6);
    rincian::tambah_rincian_item(&conn, item_baru(2, 10.0)).unwrap(); // sub B tidak ikut
    aa::set_sub(&conn, 1, &[1, 2, 3]).unwrap();
    assert!((terpakai(&conn, 1) - 916.0).abs() < 1e-6);
    // Angka Bapeda tidak pernah berubah karena rincian
    assert_eq!(aa::get(&conn, 1).unwrap().ancer.iter().map(|a| a.pagu).collect::<Vec<_>>(), [1000.0, 500.0]);
}

#[test]
fn bawaannya_program_penunjang_dan_pilihan_bertahan_melewati_uji_coba() {
    let conn = db_isi();
    conn.execute_batch("UPDATE master_sub_kegiatan SET kode = '9.99.0' || id || '.2.01.0001'").unwrap();
    let ikut = || aa::get(&conn, 1).unwrap().sub.iter().filter(|b| b.ikut).map(|b| b.master_id).collect::<Vec<_>>();
    assert_eq!(ikut(), [1]);
    aa::set_sub(&conn, 1, &[2, 3]).unwrap();
    rk::rekam(&conn, 1, None).unwrap();
    rk::buat_uji_coba(&conn, 1, "coba", None).unwrap();
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert_eq!(ikut(), [2, 3]);
}

#[test]
fn total_dari_bapeda_tersimpan_terpisah_dari_jumlah_baris() {
    let conn = db_isi();
    // Daftar yang diketik sendiri belum punya total, dan tempelan susulan tidak menebaknya
    aa::tempel(&conn, 1, &[baris("Map", 10.0)], None).unwrap();
    assert_eq!(aa::get(&conn, 1).unwrap().total, None);
    aa::tempel(&conn, 2, &[baris("x", 10.0), baris("y", 5.0)], Some(14.0)).unwrap();
    assert_eq!(aa::get(&conn, 2).unwrap().total, Some(14.0));
    aa::tempel(&conn, 2, &[baris("z", 6.0)], None).unwrap();
    assert_eq!(aa::get(&conn, 2).unwrap().total, Some(20.0));
}

#[test]
fn migrasi_22_mengembalikan_geseran_manual() {
    let conn = db_isi();
    aa::tambah(&conn, 2, &[baris("x", 70.0)]).unwrap();
    conn.execute_batch("
        DROP TABLE ancer_ancer_sub;
        ALTER TABLE ancer_ancer ADD COLUMN pagu_awal REAL NOT NULL DEFAULT 0;
        UPDATE ancer_ancer SET pagu_awal = pagu;
        UPDATE ancer_ancer SET pagu = pagu - 300 WHERE id = 1;
        UPDATE ancer_ancer SET pagu = pagu + 300 WHERE id = 2;
        UPDATE ancer_ancer SET pagu = 75 WHERE id = 3; -- dibetulkan lewat Ubah
        DELETE FROM migrasi WHERE versi >= 22;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    let pagu = |id| aa::get(&conn, id).unwrap().ancer.iter().map(|a| a.pagu).collect::<Vec<_>>();
    assert_eq!(pagu(1), [1000.0, 500.0]);
    assert_eq!(pagu(2), [75.0]);
}
