use super::tests::{angka, db_baru};
use super::*;
use crate::commands::bandingkan::Sumber;
use crate::commands::pergeseran::{periksa, HasilPergeseran, Jenis};
use crate::commands::{anggaran, ruang_kerja as rk};
use crate::models::anggaran::{DasarHukum, Penetapan, Persetujuan, TetapkanInput};

/// Dua program. Sub 1 dan 2 satu kegiatan, sub 3 kegiatan lain, sub 4 program lain. Tiap sub
/// punya satu item 1.000.000 di tiap rekening; id item = sub * 10 + id rekening.
fn db_isi() -> Connection {
    let conn = db_baru();
    conn.execute_batch("
        INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2027, 1);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
        INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.13.01', 'P1'), (2, '2.13.02', 'P2');
        INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES
            (1, 1, '2.13.01.2.01', 'K1'), (2, 1, '2.13.01.2.02', 'K2'), (3, 2, '2.13.02.2.01', 'K3');
        INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES
            (1, 1, '2.13.01.2.01.0001', 'S1'), (2, 1, '2.13.01.2.01.0002', 'S2'),
            (3, 2, '2.13.01.2.02.0001', 'S3'), (4, 3, '2.13.02.2.01.0001', 'S4');
        INSERT INTO rekening (id, kode, uraian, level) VALUES
            (1, '5.1.02.01.001.00024', 'ATK', 6), (2, '5.1.02.01.001.00025', 'Kertas', 6),
            (3, '5.1.02.01.002.00001', 'Lain', 6), (4, '5.1.02.04.001.00001', 'Perjalanan', 6),
            (5, '5.1.01.03.007.00001', 'Honor', 6), (6, '5.2.02.05.001.00001', 'Modal', 6);
        INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu)
            SELECT id, 1, id, 6000000 FROM master_sub_kegiatan;
        INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id)
            SELECT s.id * 10 + r.id, s.id, r.id FROM anggaran_sub_kegiatan s, rekening r WHERE r.id <= 6;
        INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) SELECT id, id, 'x' FROM rincian_rekening;
        INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) SELECT id, id, 'y' FROM rincian_rekening;
        INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga)
            SELECT id, id, 'item ' || id, 'bh', 10, 100000 FROM rincian_rekening;
    ").unwrap();
    conn
}

fn s(t: &str) -> Option<String> {
    Some(t.to_string())
}

fn tambah(conn: &Connection, item: i64, nilai: f64) {
    conn.execute("UPDATE rincian_item SET harga = harga + ?2 / volume WHERE id = ?1", rusqlite::params![item, nilai]).unwrap();
}

fn dasar_apbd(tanggal: &str) -> DasarHukum {
    DasarHukum {
        tanggal: s(tanggal), perda_nomor: s("9"), perda_tanggal: s("2026-12-30"),
        perkada_nomor: s("55"), perkada_tanggal: s("2026-12-31"), ..Default::default()
    }
}

fn setuju(tanggal: &str, pejabat: &[(&str, Option<&str>, &str)]) -> DasarHukum {
    DasarHukum {
        tanggal: s(tanggal),
        persetujuan: pejabat.iter().map(|(p, nomor, tgl)| Persetujuan {
            pejabat: p.to_string(), nomor: nomor.map(String::from), tanggal: s(tgl), ..Default::default()
        }).collect(),
        ..Default::default()
    }
}

fn tag(conn: &Connection, jenis: &str, rekam_id: Option<i64>, dasar: DasarHukum) -> Result<Penetapan, String> {
    anggaran::tetapkan(conn, TetapkanInput { anggaran_id: 1, jenis: jenis.into(), rekam_id, dasar })
}

/// Perubahan dilakukan pada database baru, lalu dibandingkan dengan isi awalnya.
fn setelah(ubah: impl Fn(&Connection)) -> HasilPergeseran {
    let conn = db_isi();
    let id = rk::rekam(&conn, 1, None).unwrap();
    ubah(&conn);
    periksa(&conn, Sumber::Rekam { id }, Sumber::Utama { anggaran_id: 1 }).unwrap()
}

fn geser(h: &HasilPergeseran) -> Vec<(Jenis, f64)> {
    h.geser.iter().map(|g| (g.jenis, g.nilai)).collect()
}

fn penyetuju(h: &HasilPergeseran) -> Vec<&'static str> {
    h.penyetuju.iter().map(|p| p.pejabat.kode()).collect()
}

#[test]
fn jenis_dan_penyetuju_menurut_tingkat_yang_berubah() {
    // (dari item, ke item, jenis, penyetuju)
    let kasus: [(i64, i64, Jenis, &[&str]); 8] = [
        (11, 12, Jenis::SubRincianObjek, &["ppkd"]),
        (11, 13, Jenis::RincianObjek, &["ppkd"]),
        (11, 14, Jenis::Objek, &["sekda"]),
        (11, 15, Jenis::JenisBelanja, &["kepala_daerah", "dprd"]),
        (11, 16, Jenis::Kelompok, &["kepala_daerah", "dprd"]),
        (11, 21, Jenis::SubKegiatan, &["kepala_daerah", "dprd"]),
        (11, 31, Jenis::Kegiatan, &["kepala_daerah", "dprd"]),
        (11, 44, Jenis::Program, &["kepala_daerah", "dprd"]),
    ];
    for (dari, ke, jenis, pejabat) in kasus {
        let h = setelah(|c| { tambah(c, dari, -200_000.0); tambah(c, ke, 200_000.0); });
        assert_eq!(geser(&h), [(jenis, 200_000.0)]);
        assert_eq!(penyetuju(&h), pejabat);
        assert_eq!(h.mengubah_apbd, jenis.mengubah_apbd());
        assert_eq!((h.nilai_geser, h.total_a, h.total_b), (200_000.0, 24_000_000.0, 24_000_000.0));
    }
}

#[test]
fn satu_sumber_ke_dua_tujuan_dipisah_menurut_tingkatnya() {
    // ATK -300 ribu: 100 ribu ke kertas (serumpun), 200 ribu ke perjalanan dinas (objek lain)
    let h = setelah(|c| { tambah(c, 11, -300_000.0); tambah(c, 12, 100_000.0); tambah(c, 14, 200_000.0); });
    assert_eq!(geser(&h), [(Jenis::Objek, 200_000.0), (Jenis::SubRincianObjek, 100_000.0)]);
    assert_eq!(penyetuju(&h), ["sekda", "ppkd"]);
    assert_eq!(h.sub_kegiatan.len(), 1);
    assert_eq!(h.sub_kegiatan[0].rekening.len(), 3);
    assert_eq!(h.sub_kegiatan[0].rekening[0].item[0].perubahan, ["harga 100.000 → 70.000"]);
}

#[test]
fn total_berubah_dan_isi_dalam_rekening_yang_sama() {
    let h = setelah(|c| tambah(c, 11, 500_000.0));
    assert_eq!((geser(&h), h.nilai_geser), (vec![(Jenis::TotalBerubah, 500_000.0)], 0.0));
    let h = setelah(|c| tambah(c, 11, -500_000.0));
    assert_eq!(geser(&h), [(Jenis::TotalBerubah, -500_000.0)]);
    assert!(h.mengubah_apbd);

    // Volume dan harga berubah, total rekening tetap
    let h = setelah(|c| { c.execute("UPDATE rincian_item SET volume = 20, harga = 50000 WHERE id = 11", []).unwrap(); });
    assert_eq!((geser(&h), penyetuju(&h)), (vec![(Jenis::Uraian, 0.0)], vec!["pengguna_anggaran"]));
    let h = setelah(|c| { c.execute("UPDATE rincian_keterangan SET label = 'z' WHERE id = 11", []).unwrap(); });
    assert_eq!(geser(&h), [(Jenis::Uraian, 0.0)]);
}

#[test]
fn yang_bukan_pergeseran_diabaikan() {
    let h = setelah(|c| {
        // Realisasi, pembulatan PPN, dan rekening baru yang masih kosong
        c.execute_batch("UPDATE rincian_item SET realisasi = 400000 WHERE id = 11;
            DELETE FROM rincian_item WHERE id = 46; DELETE FROM rincian_keterangan WHERE id = 46;
            DELETE FROM rincian_pengelompokan WHERE id = 46;
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (146, 46, 'x');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (146, 146, 'y');
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (146, 146, 'item 46', 'bh', 10, 100000);
            INSERT INTO rekening (id, kode, uraian, level) VALUES (7, '5.1.02.02.001.00001', 'Jasa', 6);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (90, 1, 7);").unwrap();
    });
    // Item yang diketik ulang dengan id baru tetap dikenali sebagai item yang sama
    assert!(h.geser.is_empty() && h.sub_kegiatan.is_empty() && h.benturan.is_empty(), "{h:?}");
}

#[test]
fn realisasi_yang_terlampaui_ditandai() {
    let conn = db_isi();
    let id = rk::rekam(&conn, 1, None).unwrap();
    conn.execute("UPDATE rincian_item SET realisasi = 900000 WHERE id IN (11, 12, 13)", []).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    tambah(&conn, 11, -200_000.0);
    tambah(&conn, 14, 1_200_000.0);
    conn.execute("DELETE FROM rincian_item WHERE id = 12", []).unwrap();
    let h = periksa(&conn, Sumber::Rekam { id }, Sumber::UjiCoba { id: a }).unwrap();
    let b: Vec<_> = h.benturan.iter().map(|b| (b.item.as_str(), b.realisasi, b.anggaran)).collect();
    assert_eq!(b, [("item 11", 900_000.0, 800_000.0), ("item 12", 900_000.0, 0.0)]);
}

#[test]
fn uji_coba_diperiksa_tanpa_berpindah() {
    let conn = db_isi();
    let id = rk::rekam(&conn, 1, None).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    tambah(&conn, 11, -100_000.0);
    tambah(&conn, 14, 100_000.0);
    let cek = |b: Sumber| periksa(&conn, Sumber::Rekam { id }, b).unwrap().geser.len();
    assert_eq!((cek(Sumber::UjiCoba { id: a }), cek(Sumber::Utama { anggaran_id: 1 })), (1, 0));
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert_eq!((cek(Sumber::UjiCoba { id: a }), cek(Sumber::Utama { anggaran_id: 1 })), (1, 0));
}

#[test]
fn riwayat_dpa_pergeseran_dppa_pergeseran() {
    let conn = db_isi();
    let sekda = |tgl: &str| setuju(tgl, &[("sekda", None, tgl)]);
    assert!(tag(&conn, "PERGESERAN_DPA", None, sekda("2027-02-01")).unwrap_err().contains("Belum ada tag DPA"));
    let dpa = tag(&conn, "DPA", None, dasar_apbd("2027-01-04")).unwrap();
    assert!(tag(&conn, "PERGESERAN_DPA", None, sekda("2027-02-01")).unwrap_err().contains("Tidak ada yang bergeser"));

    tambah(&conn, 11, -100_000.0);
    tambah(&conn, 14, 100_000.0);
    assert!(tag(&conn, "PERGESERAN_DPPA", None, sekda("2027-02-01")).unwrap_err().contains("bukan Pergeseran DPPA"));
    let e = tag(&conn, "PERGESERAN_DPA", None, setuju("2027-02-01", &[("ppkd", None, "2027-02-01")])).unwrap_err();
    assert!(e.contains("tanggal persetujuan Sekretaris Daerah"), "{e}");
    let e = tag(&conn, "PERGESERAN_DPA", None, setuju("2027-02-01", &[("sekda", None, "2027-02-02")])).unwrap_err();
    assert!(e.contains("lebih awal dari persetujuan"), "{e}");
    assert!(tag(&conn, "PERGESERAN_DPA", None, sekda("2027-01-03")).unwrap_err().contains("lebih awal dari DPA"));
    assert_eq!(rk::get_rekam(&conn, 1).unwrap().len(), 1);

    let g1 = tag(&conn, "PERGESERAN_DPA", None, sekda("2027-02-01")).unwrap();
    assert_eq!((g1.nama.as_str(), g1.dasar_id, g1.kurang.len()), ("Pergeseran DPA 1", Some(dpa.id), 0));
    assert_eq!(g1.dasar.persetujuan[0].jenis, ["Antar objek"]);

    // Mendahului Perubahan APBD: wajib ketetapan Kepala Daerah dan pemberitahuan DPRD, bernomor
    tambah(&conn, 11, -100_000.0);
    tambah(&conn, 21, 100_000.0);
    let khusus = |nomor| setuju("2027-03-05", &[("kepala_daerah", nomor, "2027-03-01"), ("dprd", Some("B/1"), "2027-03-02")]);
    assert!(tag(&conn, "PERGESERAN_DPA", None, khusus(None)).unwrap_err().contains("nomor ketetapan Kepala Daerah"));
    let g2 = tag(&conn, "PERGESERAN_DPA", None, khusus(Some("100"))).unwrap();
    assert_eq!((g2.nama.as_str(), g2.dasar_id), ("Pergeseran DPA 2", Some(g1.id)));

    let dppa = tag(&conn, "DPPA", None, dasar_apbd("2027-09-30")).unwrap();
    tambah(&conn, 11, -100_000.0);
    tambah(&conn, 12, 100_000.0);
    let g3 = tag(&conn, "PERGESERAN_DPPA", None, setuju("2027-10-20", &[("ppkd", None, "2027-10-19")])).unwrap();
    assert_eq!((g3.nama.as_str(), g3.dasar_id), ("Pergeseran DPPA 1", Some(dppa.id)));
    let nama: Vec<_> = anggaran::get_penetapan(&conn, 1).unwrap().into_iter().map(|p| p.nama).collect();
    assert_eq!(nama, ["DPA", "Pergeseran DPA 1", "Pergeseran DPA 2", "DPPA", "Pergeseran DPPA 1"]);

    // Yang bisa diperbaiki hanya nomor dan tanggal; pejabatnya tetap
    let g1b = anggaran::perbaiki_dasar_hukum(&conn, g1.id, setuju("2027-02-03", &[("sekda", Some(" 900/7 "), "2027-02-02"), ("ppkd", None, "2027-02-02")])).unwrap();
    assert_eq!(g1b.dasar.persetujuan.len(), 1);
    assert_eq!((g1b.dasar.persetujuan[0].nomor.as_deref(), &g1b.dasar.persetujuan[0].jenis), (Some("900/7"), &g1.dasar.persetujuan[0].jenis));
    assert!(anggaran::perbaiki_dasar_hukum(&conn, g1.id, sekda("2027-04-01")).unwrap_err().contains("melewati Pergeseran DPA 2"));
    assert!(anggaran::perbaiki_dasar_hukum(&conn, dpa.id, dasar_apbd("2027-06-01")).unwrap_err().contains("melewati Pergeseran DPA 1"));
    assert!(conn.execute("UPDATE penetapan SET dasar_id = NULL", []).is_err());
}

#[test]
fn migrasi_19_mempertahankan_tag_yang_ada() {
    let conn = db_isi();
    tag(&conn, "DPA", None, dasar_apbd("2027-01-04")).unwrap();
    let isi = |c: &Connection| c.query_row(
        "SELECT id || jenis || tanggal || data_json || created_at || perda_nomor || perkada_tanggal || rekam_id FROM penetapan",
        [], |r| r.get::<_, String>(0)).unwrap();
    let sebelum = isi(&conn);
    conn.execute_batch("
        PRAGMA foreign_keys = OFF;
        DROP TRIGGER penetapan_tidak_bisa_diubah;
        ALTER TABLE penetapan DROP COLUMN dasar_id;
        ALTER TABLE penetapan DROP COLUMN pergeseran_ke;
        ALTER TABLE penetapan DROP COLUMN persetujuan_json;
        DELETE FROM migrasi WHERE versi >= 19;
        PRAGMA foreign_keys = ON;").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(isi(&conn), sebelum);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND tbl_name = 'penetapan'"), 2);
    assert!(conn.execute("DELETE FROM penetapan", []).is_err());
    tambah(&conn, 11, -100_000.0);
    tambah(&conn, 12, 100_000.0);
    tag(&conn, "PERGESERAN_DPA", None, setuju("2027-02-01", &[("ppkd", None, "2027-02-01")])).unwrap();
    assert_eq!(jumlah_relasi_rusak(&conn).unwrap(), 0);
}

#[test]
fn sumber_dana_tampil_tanpa_menebak_penyetujunya() {
    let ganti = "INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'DAU', 'DAU');
                 UPDATE rincian_pengelompokan SET sumber_dana_id = 1 WHERE id = 11;";
    let h = setelah(|c| c.execute_batch(ganti).unwrap());
    assert!(geser(&h).is_empty() && h.penyetuju.is_empty());
    assert_eq!(h.sub_kegiatan[0].rekening[0].item[0].perubahan, ["sumber dana (belum diisi) → DAU"]);
    // Nama kelompok yang berganti tetap perubahan uraian
    let h = setelah(|c| { c.execute("UPDATE rincian_pengelompokan SET label = 'z' WHERE id = 11", []).unwrap(); });
    assert_eq!(geser(&h), [(Jenis::Uraian, 0.0)]);
}
