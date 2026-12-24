use super::tests::{angka, db_baru, db_v9, item_baru};
use super::*;
use crate::commands::terapkan::{self, Asal, DaftarPerubahan, Perubahan};
use crate::commands::{anggaran, kegiatan, rincian, ruang_kerja as rk, tahun_anggaran};
use crate::models::anggaran::{BuatSuratEdaranInput, DasarHukum, TetapkanInput};
use crate::models::ruang_kerja::{HasilMuat, Isi};

/// Anggaran 1: sub kegiatan A dan B, masing-masing satu item (id 1 dan 2) seharga 100 dan 200.
fn db_isi() -> Connection {
    let conn = db_baru();
    conn.execute_batch("
        INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2027, 1), (2, 2028, 0);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1), (2, 2);
        INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (1, 1, 'DAU', 'DAU');
        INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'Program');
        INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'Kegiatan');
        INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'Sub A'), (2, 1, 'B', 'Sub B');
        INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1', 'Belanja', 1);
        INSERT INTO shs (id, tahun_anggaran_id, kode, uraian, satuan, harga) VALUES (1, 1, 'S1', 'Kertas', 'rim', 100);
        INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id, lokasi) VALUES
            (1, 1, 1, 1000, 1, 'Amlapura'), (2, 1, 2, 2000, NULL, NULL), (3, 2, 1, 9000, NULL, NULL);
        INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1), (2, 2, 1);
        INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, sumber_dana_id) VALUES (1, 1, 'x', 1), (2, 2, 'y', NULL);
        INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'y');
        INSERT INTO rincian_item (id, rincian_keterangan_id, shs_id, uraian, satuan, volume, koef2, satuan2, harga, ppn) VALUES
            (1, 1, 1, 'Kertas', 'rim', 0.1, 3, 'kali', 100.7, 11), (2, 2, NULL, 'Honor', 'org', 1, NULL, NULL, 200, 0);
    ").unwrap();
    conn
}

/// Dasar hukum yang lengkap untuk APBD, DPA, dan DPPA
fn dasar() -> DasarHukum {
    let s = |t: &str| Some(t.to_string());
    DasarHukum {
        nomor: s("900/12"), tanggal: s("2027-01-04"), surat_edaran_id: None,
        perda_nomor: s("9 Tahun 2026"), perda_tanggal: s("2026-12-30"),
        perkada_nomor: s("55 Tahun 2026"), perkada_tanggal: s("2026-12-31"), persetujuan: Vec::new(),
    }
}

fn tag(jenis: &str, rekam_id: Option<i64>, dasar: DasarHukum) -> TetapkanInput {
    TetapkanInput { anggaran_id: 1, jenis: jenis.into(), rekam_id, dasar }
}

fn isi(conn: &Connection) -> Isi {
    rk::baca_isi(conn, 1).unwrap()
}

fn harga(conn: &Connection, id: i64, nilai: f64) {
    conn.execute("UPDATE rincian_item SET harga = ?2 WHERE id = ?1", rusqlite::params![id, nilai]).unwrap();
}

fn perubahan(conn: &Connection, id: i64) -> DaftarPerubahan {
    terapkan::get_perubahan(conn, id).unwrap()
}

fn pilih(d: &DaftarPerubahan, syarat: impl Fn(&Perubahan) -> bool) -> Vec<String> {
    d.semua().filter(|p| syarat(p)).map(|p| p.kunci.clone()).collect()
}

fn terapkan_semua(conn: &Connection, id: i64) -> Result<HasilMuat, String> {
    terapkan::terapkan(conn, id, &pilih(&perubahan(conn, id), |_| true))
}

fn terapkan_saran(conn: &Connection, id: i64) -> HasilMuat {
    terapkan::terapkan(conn, id, &pilih(&perubahan(conn, id), |p| p.disarankan)).unwrap()
}

fn cari<'a>(d: &'a DaftarPerubahan, label: &str) -> &'a Perubahan {
    d.semua().find(|p| p.label == label).unwrap()
}

fn pesan_rekam(conn: &Connection) -> Vec<Option<String>> {
    rk::get_ruang_kerja(conn, 1).unwrap().rekam.into_iter().map(|r| r.pesan).collect()
}

fn sehat(conn: &Connection) {
    assert_eq!(jumlah_relasi_rusak(conn).unwrap(), 0);
    // Salinan anggaran utama ada tepat selama uji coba aktif
    assert_eq!(angka(conn, "SELECT COUNT(*) FROM anggaran
        WHERE (uji_coba_aktif_id IS NULL) != (isi_utama_json IS NULL)"), 0);
}

#[test]
fn rekam_lalu_pulihkan_mengembalikan_isi_persis() {
    let conn = db_isi();
    let awal = isi(&conn);
    let id = rk::rekam(&conn, 1, Some("  awal ".into())).unwrap();
    assert!(rk::rekam(&conn, 1, None).unwrap_err().contains("Tidak ada perubahan"));

    harga(&conn, 1, 555.0);
    rincian::tambah_rincian_item(&conn, item_baru(2, 7.0)).unwrap();
    kegiatan::hapus_anggaran_sub_kegiatan(&conn, 1).unwrap();
    let diubah = isi(&conn);
    assert!(rk::get_ruang_kerja(&conn, 1).unwrap().belum_direkam);

    assert_eq!(rk::pulihkan_rekam(&conn, id).unwrap(), HasilMuat::default());
    assert_eq!(isi(&conn), awal);
    sehat(&conn);

    // Isi sebelum dipulihkan tidak hilang
    let rekam = rk::get_ruang_kerja(&conn, 1).unwrap().rekam;
    assert_eq!(rekam.len(), 2);
    assert!(rekam[0].jenis == "otomatis" && rekam[1].jenis == "manual");
    assert_eq!(rekam[1].pesan.as_deref(), Some("awal"));
    assert_eq!(rekam[0].induk_id, Some(id));
    rk::pulihkan_rekam(&conn, rekam[0].id).unwrap();
    assert_eq!(isi(&conn), diubah);
    // Tahun lain tidak tersentuh
    assert_eq!(rk::baca_isi(&conn, 2).unwrap().sub_kegiatan[0].pagu, 9000.0);
}

#[test]
fn uji_coba_terpisah_dari_anggaran_utama_dan_sesamanya() {
    let conn = db_isi();
    let utama = isi(&conn);
    let a = rk::buat_uji_coba(&conn, 1, "Skenario A", None).unwrap();
    assert_eq!(isi(&conn), utama);
    harga(&conn, 1, 1.0);
    let isi_a = isi(&conn);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert_eq!(isi(&conn), utama);
    sehat(&conn);

    let b = rk::buat_uji_coba(&conn, 1, "Skenario B", None).unwrap();
    kegiatan::hapus_anggaran_sub_kegiatan(&conn, 2).unwrap();
    let baru_b = rincian::tambah_rincian_item(&conn, item_baru(1, 9.0)).unwrap();
    let isi_b = isi(&conn);
    rk::pindah_uji_coba(&conn, 1, Some(a)).unwrap();
    assert_eq!(isi(&conn), isi_a);
    // Id item baru tidak pernah sama dengan item di skenario lain
    assert!(rincian::tambah_rincian_item(&conn, item_baru(1, 9.0)).unwrap() > baru_b);
    rk::pindah_uji_coba(&conn, 1, Some(b)).unwrap();
    assert_eq!(isi(&conn), isi_b);

    let r = rk::get_ruang_kerja(&conn, 1).unwrap();
    assert_eq!(r.uji_coba_aktif_id, Some(b));
    assert_eq!(r.utama, utama.ringkasan());
    assert_eq!(r.uji_coba[1].ringkasan, isi_b.ringkasan());
    // Kedua skenario berangkat dari isi yang sama, jadi berbagi satu rekam dasar
    assert_eq!(r.rekam.len(), 1);
    assert_eq!(r.uji_coba[0].rekam_dasar_id, r.uji_coba[1].rekam_dasar_id);

    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert_eq!(isi(&conn), utama);
    sehat(&conn);
}

#[test]
fn buang_uji_coba_aktif_kembali_ke_utama() {
    let conn = db_isi();
    let utama = isi(&conn);
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 1.0);
    rk::rekam(&conn, 1, Some("di A".into())).unwrap();
    harga(&conn, 1, 2.0);
    // Skenario B dicabangkan dari A
    let b = rk::buat_uji_coba(&conn, 1, "B", None).unwrap();
    rincian::hapus_rincian_item(&conn, 2).unwrap();
    rk::rekam(&conn, 1, Some("di B".into())).unwrap();
    let isi_b = isi(&conn);

    rk::pindah_uji_coba(&conn, 1, Some(a)).unwrap();
    rk::buang_uji_coba(&conn, a).unwrap();
    assert_eq!(isi(&conn), utama);
    sehat(&conn);
    rk::pindah_uji_coba(&conn, 1, Some(b)).unwrap();
    assert_eq!(isi(&conn), isi_b);
    let pesan = pesan_rekam(&conn);
    assert!(pesan.contains(&Some("di B".into())) && !pesan.contains(&Some("di A".into())));
}

#[test]
fn terapkan_mengganti_utama_dan_bisa_dibatalkan() {
    let conn = db_isi();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    rincian::hapus_rincian_item(&conn, 2).unwrap();
    let isi_a = isi(&conn);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    // Anggaran utama berubah setelah skenario dibuat, dan item 2 sudah terealisasi
    harga(&conn, 1, 77.0);
    rincian::update_realisasi(&conn, 2, 50.0).unwrap();
    let sebelum = isi(&conn);

    let hasil = terapkan_semua(&conn, a).unwrap();
    assert_eq!(hasil.realisasi_hilang, 1);
    assert_eq!(isi(&conn), isi_a);
    let r = rk::get_ruang_kerja(&conn, 1).unwrap();
    assert_eq!((r.uji_coba_aktif_id, r.uji_coba.len(), r.belum_direkam), (None, 1, false));
    assert_eq!(r.rekam[0].pesan.as_deref(), Some("Menerapkan uji coba \"A\""));
    sehat(&conn);

    rk::pulihkan_rekam(&conn, r.rekam[1].id).unwrap();
    assert_eq!(isi(&conn), sebelum);
}

#[test]
fn terapkan_dari_dalam_uji_coba_memakai_isi_terbaru() {
    let conn = db_isi();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 42.0);
    let isi_a = isi(&conn);
    terapkan_semua(&conn, a).unwrap();
    assert_eq!(isi(&conn), isi_a);
    sehat(&conn);
}

#[test]
fn realisasi_selalu_menurut_anggaran_utama() {
    let conn = db_isi();
    let lama = rk::rekam(&conn, 1, None).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    assert!(rincian::update_realisasi(&conn, 1, 5.0).unwrap_err().contains("\"A\""));
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    rincian::update_realisasi(&conn, 1, 10.0).unwrap();
    // Realisasi bukan perubahan rencana
    assert!(!rk::get_ruang_kerja(&conn, 1).unwrap().belum_direkam);

    rk::pindah_uji_coba(&conn, 1, Some(a)).unwrap();
    assert_eq!(angka(&conn, "SELECT CAST(realisasi AS INTEGER) FROM rincian_item WHERE id = 1"), 10);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    rk::pulihkan_rekam(&conn, lama).unwrap();
    assert_eq!(angka(&conn, "SELECT CAST(realisasi AS INTEGER) FROM rincian_item WHERE id = 1"), 10);
}

#[test]
fn penetapan_hanya_dari_utama_dan_berisi_sampai_item() {
    let conn = db_isi();
    let input = || tag("DPA", None, dasar());
    let dpa = anggaran::tetapkan(&conn, input()).unwrap();
    rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    assert!(anggaran::tetapkan(&conn, input()).is_err());
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    conn.execute("UPDATE anggaran_sub_kegiatan SET pagu = 1500 WHERE id = 1", []).unwrap();
    let kedua = anggaran::tetapkan(&conn, input()).unwrap();

    let json: String = conn.query_row("SELECT data_json FROM penetapan WHERE id = ?1", [dpa.id], |r| r.get(0)).unwrap();
    let simpanan: Isi = serde_json::from_str(&json).unwrap();
    assert_eq!(simpanan.semua_item().count(), 2);
    let banding = anggaran::bandingkan_penetapan(&conn, dpa.id, kedua.id).unwrap();
    assert_eq!((banding.total_pagu_a, banding.total_pagu_b), (3000.0, 3500.0));
}

#[test]
fn master_yang_dihapus_tidak_merusak_isi_tersimpan() {
    let conn = db_isi();
    let id = rk::rekam(&conn, 1, None).unwrap();
    for sub in [1, 2] {
        kegiatan::hapus_anggaran_sub_kegiatan(&conn, sub).unwrap();
    }
    conn.execute_batch("DELETE FROM anggaran_sub_kegiatan WHERE id = 3; DELETE FROM shs; DELETE FROM rekening;
        DELETE FROM sumber_dana; DELETE FROM master_sub_kegiatan WHERE id = 2;").unwrap();

    // Sub kegiatan tidak bisa ditebak induknya: ditolak, dan tidak ada yang berubah
    let pesan = rk::pulihkan_rekam(&conn, id).unwrap_err();
    assert!(pesan.contains("Sub kegiatan B Sub B"), "{pesan}");
    assert_eq!(isi(&conn), Isi::default());
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rekam"), 1);

    conn.execute("INSERT INTO master_sub_kegiatan (master_kegiatan_id, kode, uraian) VALUES (1, 'B', 'Sub B')", []).unwrap();
    assert_eq!(rk::pulihkan_rekam(&conn, id).unwrap().shs_dilepas, 1);
    assert_eq!(isi(&conn).semua_item().count(), 2);
    assert_eq!(isi(&conn).sub_kegiatan[0].rekening[0].kode, "5.1");
    sehat(&conn);
}

#[test]
fn hapus_rekam_menyambung_induk() {
    let conn = db_isi();
    let r1 = rk::rekam(&conn, 1, None).unwrap();
    harga(&conn, 1, 1.0);
    let r2 = rk::rekam(&conn, 1, None).unwrap();
    harga(&conn, 1, 2.0);
    rk::rekam(&conn, 1, None).unwrap();
    rk::hapus_rekam(&conn, r2).unwrap();
    assert_eq!(rk::get_ruang_kerja(&conn, 1).unwrap().rekam[0].induk_id, Some(r1));
}

#[test]
fn uji_coba_dari_rekam_dan_validasi() {
    let conn = db_isi();
    let awal = isi(&conn);
    let id = rk::rekam(&conn, 1, None).unwrap();
    harga(&conn, 1, 1.0);
    let sekarang = isi(&conn);
    let a = rk::buat_uji_coba(&conn, 1, "Dari awal", Some(id)).unwrap();
    assert_eq!(isi(&conn), awal);
    rk::ubah_nama_uji_coba(&conn, a, " Baru ").unwrap();
    assert_eq!(rk::get_uji_coba_aktif(&conn, 1).unwrap().unwrap().nama, "Baru");
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    assert_eq!(isi(&conn), sekarang);

    assert!(rk::buat_uji_coba(&conn, 1, "  ", None).is_err());
    assert!(rk::buat_uji_coba(&conn, 2, "x", Some(id)).is_err());
    assert!(rk::pindah_uji_coba(&conn, 2, Some(a)).is_err());
    assert!(tahun_anggaran::hapus(&conn, 1).unwrap_err().contains("1 uji coba, 1 rekam"));
}

#[test]
fn rekam_berfungsi_di_database_hasil_migrasi() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();
    let awal = isi(&conn);
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    kegiatan::hapus_anggaran_sub_kegiatan(&conn, awal.sub_kegiatan[0].id).unwrap();
    rk::buang_uji_coba(&conn, a).unwrap();
    assert_eq!(isi(&conn), awal);
    sehat(&conn);
}

#[test]
fn isi_rekam_tetap_tetapi_rekam_bebas_bisa_dihapus() {
    let conn = db_isi();
    let a = rk::rekam(&conn, 1, Some("a".into())).unwrap();
    harga(&conn, 1, 5.0);
    let b = rk::rekam(&conn, 1, None).unwrap();
    assert!(conn.execute("UPDATE rekam SET pesan = 'ubah'", []).is_err());
    assert!(conn.execute("UPDATE rekam SET data_json = '{}'", []).is_err());
    rk::hapus_rekam(&conn, a).unwrap();
    let sisa = rk::get_rekam(&conn, 1).unwrap();
    assert_eq!((sisa.len(), sisa[0].id, sisa[0].induk_id), (1, b, None));
}

#[test]
fn ganti_tahap_dan_penetapan_membuat_rekam() {
    let conn = db_isi();
    anggaran::update_tahap(&conn, 1, "rka").unwrap();
    anggaran::update_tahap(&conn, 1, "rka").unwrap(); // tahap sama: tidak ada rekam baru
    let dpa = |jenis: &str, nomor: Option<&str>| {
        anggaran::tetapkan(&conn, tag(jenis, None, DasarHukum { nomor: nomor.map(String::from), ..dasar() })).unwrap()
    };
    let p1 = dpa("DPA", Some("900/12"));
    conn.execute("UPDATE anggaran_sub_kegiatan SET pagu = 5000 WHERE id = 1", []).unwrap();
    let p2 = dpa("DPPA", None);

    let r = rk::get_rekam(&conn, 1).unwrap();
    let jenis: Vec<_> = r.iter().map(|r| (r.jenis.as_str(), r.tahap.as_deref())).collect();
    assert_eq!(jenis, [("penetapan", Some("rka")), ("penetapan", Some("rka")), ("otomatis", Some("rka"))]);
    assert_eq!(r[1].pesan.as_deref(), Some("Penetapan DPA"));
    assert_eq!(r[2].pesan.as_deref(), Some("Tahap diubah: bebas → rka"));
    assert!(p1.sampai_item && p1.rekam_id == Some(r[1].id));

    // Riwayat resmi tidak bisa dihapus
    assert!(rk::hapus_rekam(&conn, r[1].id).unwrap_err().contains("tag resmi"));
    let beda = anggaran::bandingkan_penetapan(&conn, p1.id, p2.id).unwrap();
    assert_eq!(beda.total_pagu_b - beda.total_pagu_a, 4000.0);

    // Tahun yang masih kosong tidak direkam saat ganti tahap
    conn.execute("DELETE FROM anggaran_sub_kegiatan WHERE anggaran_id = 2", []).unwrap();
    anggaran::update_tahap(&conn, 2, "ppas").unwrap();
    assert!(rk::get_rekam(&conn, 2).unwrap().is_empty());
}

#[test]
fn tag_wajib_punya_dasar_hukum() {
    let conn = db_isi();
    let gagal = |jenis: &str, d: DasarHukum| anggaran::tetapkan(&conn, tag(jenis, None, d)).unwrap_err();
    for jenis in ["APBD", "DPA", "DPPA"] {
        let e = gagal(jenis, DasarHukum { perda_nomor: Some("  ".into()), perkada_tanggal: None, ..dasar() });
        assert!(e.contains("nomor Perda") && e.contains("tanggal Perkada") && !e.contains("tanggal Perda "), "{e}");
    }
    assert!(gagal("DPA", DasarHukum { tanggal: None, ..dasar() }).contains("tanggal pengesahan DPA"));
    assert!(gagal("DPA", DasarHukum { tanggal: Some("2026-12-30".into()), ..dasar() }).contains("lebih awal"));
    assert!(gagal("DPA", DasarHukum { perda_tanggal: Some("2026-02-30".into()), ..dasar() }).contains("tidak valid"));
    assert!(gagal("RKA", dasar()).contains("Surat Edaran"));
    assert!(gagal("KUA", dasar()).contains("tidak dikenal"));
    let lain = anggaran::buat_surat_edaran(&conn, BuatSuratEdaranInput {
        anggaran_id: 2, jenis: "normal".into(), nomor: "SE-28".into(), tanggal: "2027-08-01".into(), catatan: None,
    }).unwrap();
    assert!(gagal("RKA", DasarHukum { surat_edaran_id: Some(lain.id), ..dasar() }).contains("tidak ditemukan"));
    // Yang ditolak tidak meninggalkan rekam
    assert!(rk::get_rekam(&conn, 1).unwrap().is_empty());
}

#[test]
fn tag_pada_rekam_lama_tidak_mengubah_isi_dan_menguncinya() {
    let conn = db_isi();
    let se = anggaran::buat_surat_edaran(&conn, BuatSuratEdaranInput {
        anggaran_id: 1, jenis: "normal".into(), nomor: "SE-1".into(), tanggal: "2026-08-01".into(), catatan: None,
    }).unwrap();
    let isi_rka = isi(&conn);
    let lama = rk::rekam(&conn, 1, Some("RKA final".into())).unwrap();
    harga(&conn, 1, 999.0);
    let dpa = anggaran::tetapkan(&conn, tag("DPA", None, dasar())).unwrap();
    let sekarang = isi(&conn);

    // Tetap bisa sambil mengerjakan uji coba, karena yang ditandai rekam anggaran utama
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    let rekam_a = rk::simpan_rekam(&conn, 1, &isi(&conn), None, "manual").unwrap();
    let rka = anggaran::tetapkan(&conn, tag("RKA", Some(lama), DasarHukum { surat_edaran_id: Some(se.id), ..Default::default() })).unwrap();
    assert!(anggaran::tetapkan(&conn, tag("APBD", Some(rekam_a), dasar())).unwrap_err().contains("Terapkan dulu"));
    assert!(anggaran::tetapkan(&conn, TetapkanInput { anggaran_id: 2, ..tag("APBD", Some(lama), dasar()) }).unwrap_err().contains("tahun anggaran lain"));
    assert!(anggaran::tetapkan(&conn, tag("RKA", Some(lama), rka.dasar.clone())).unwrap_err().contains("sudah diberi tag"));
    rk::buang_uji_coba(&conn, a).unwrap();
    assert_eq!(isi(&conn), sekarang);

    assert_eq!((rka.rekam_id, rka.dasar.nomor.as_deref(), rka.dasar.tanggal.as_deref()), (Some(lama), Some("SE-1"), Some("2026-08-01")));
    assert!(rka.sampai_item && rka.kurang.is_empty());
    assert_eq!(rk::dari_json(&anggaran::get_penetapan_json(&conn, rka.id).unwrap()).unwrap(), isi_rka);
    // Satu rekam boleh punya beberapa tag, dan urutannya menurut tanggal dokumen
    let apbd = anggaran::tetapkan(&conn, tag("APBD", Some(lama), dasar())).unwrap();
    assert_eq!((apbd.dasar.nomor.as_deref(), apbd.dasar.tanggal.as_deref()), (Some("9 Tahun 2026"), Some("2026-12-30")));
    let urut: Vec<_> = anggaran::get_penetapan(&conn, 1).unwrap().iter().map(|p| p.id).collect();
    assert_eq!(urut, [rka.id, apbd.id, dpa.id]);

    assert!(rk::hapus_rekam(&conn, lama).unwrap_err().contains("tag resmi"));
    assert!(anggaran::hapus_surat_edaran(&conn, se.id).unwrap_err().contains("dasar tag resmi"));
    rk::pulihkan_rekam(&conn, lama).unwrap();
    assert_eq!(isi(&conn), isi_rka);
    sehat(&conn);
}

#[test]
fn dasar_hukum_bisa_diperbaiki_tetapi_isi_tag_tidak() {
    let conn = db_isi();
    let p = anggaran::tetapkan(&conn, tag("DPA", None, dasar())).unwrap();
    let json = anggaran::get_penetapan_json(&conn, p.id).unwrap();
    let baru = DasarHukum { nomor: Some(" 900/21 ".into()), ..dasar() };
    let hasil = anggaran::perbaiki_dasar_hukum(&conn, p.id, baru.clone()).unwrap();
    assert_eq!(hasil.dasar.nomor.as_deref(), Some("900/21"));
    anggaran::perbaiki_dasar_hukum(&conn, p.id, baru).unwrap(); // sama: tidak dicatat lagi
    assert!(anggaran::perbaiki_dasar_hukum(&conn, p.id, DasarHukum::default()).is_err());
    assert_eq!(anggaran::get_penetapan_json(&conn, p.id).unwrap(), json);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM jejak_rekam WHERE aksi = 'perbaiki_dasar_hukum'
        AND nilai_lama LIKE '%900/12%' AND nilai_baru LIKE '%900/21%'"), 1);
    assert!(conn.execute("UPDATE penetapan SET data_json = '{}'", []).is_err());
    assert!(conn.execute("DELETE FROM penetapan", []).is_err());
}

#[test]
fn terapkan_per_item_tidak_menimpa_perubahan_utama() {
    let conn = db_isi();
    let tambah = |uraian: &str, harga: f64| {
        let id = rincian::tambah_rincian_item(&conn, item_baru(1, harga)).unwrap();
        conn.execute("UPDATE rincian_item SET uraian = ?2 WHERE id = ?1", rusqlite::params![id, uraian]).unwrap();
        id
    };
    let (map, pena, tinta) = (tambah("Map", 10.0), tambah("Pena", 20.0), tambah("Tinta", 30.0));
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 111.0); // hanya di uji coba
    harga(&conn, map, 11.0); // bentrok
    rincian::hapus_rincian_item(&conn, tinta).unwrap();
    tambah("Baru", 40.0);
    conn.execute("UPDATE anggaran_sub_kegiatan SET pagu = 1100 WHERE id = 1", []).unwrap();
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    harga(&conn, map, 12.0);
    harga(&conn, pena, 22.0); // hanya di utama
    conn.execute("UPDATE anggaran_sub_kegiatan SET pagu = 2500 WHERE id = 2", []).unwrap();
    let utama = isi(&conn);
    let isi_a: String = conn.query_row("SELECT data_json FROM uji_coba", [], |r| r.get(0)).unwrap();

    // Melihat daftarnya tidak mengubah apa pun
    let d = perubahan(&conn, a);
    assert_eq!((isi(&conn), rk::get_rekam(&conn, 1).unwrap().len()), (utama, 1));
    let ringkas = |l: &str| { let p = cari(&d, l); (p.jenis, p.asal, p.disarankan) };
    assert_eq!(d.semua().count(), 7);
    assert_eq!(ringkas("Kertas"), ("ubah", Asal::Uji, true));
    assert_eq!(ringkas("Map"), ("ubah", Asal::Keduanya, false));
    assert_eq!(ringkas("Pena"), ("ubah", Asal::Utama, false));
    assert_eq!(ringkas("Tinta"), ("hapus", Asal::Uji, true));
    assert_eq!(ringkas("Baru"), ("tambah", Asal::Uji, true));
    assert_eq!(ringkas("Sub A"), ("ubah", Asal::Uji, true));
    assert_eq!(ringkas("Sub B"), ("ubah", Asal::Utama, false));
    assert_eq!(cari(&d, "Map").perubahan, ["harga 12 → 11"]);
    assert_eq!(cari(&d, "Map").di_utama, ["harga 10 → 12"]);

    // Hanya dua yang dipilih
    terapkan::terapkan(&conn, a, &pilih(&d, |p| ["Kertas", "Baru"].contains(&p.label.as_str()))).unwrap();
    let nilai = |u: &str| isi(&conn).semua_item().find(|i| i.uraian == u).map(|i| i.harga);
    assert_eq!((nilai("Kertas"), nilai("Baru")), (Some(111.0), Some(40.0)));
    assert_eq!((nilai("Map"), nilai("Pena"), nilai("Tinta")), (Some(12.0), Some(22.0), Some(30.0)));
    assert_eq!(isi(&conn).ringkasan().total_pagu, 3500.0);
    assert_eq!(pesan_rekam(&conn)[0].as_deref(), Some("Menerapkan 2 dari 5 perubahan uji coba \"A\""));
    assert_eq!(conn.query_row("SELECT data_json FROM uji_coba", [], |r| r.get::<_, String>(0)).unwrap(), isi_a);

    // Sisanya masih bisa dipilih nanti, dan yang sudah masuk lalu diubah di utama tidak ditawarkan lagi
    harga(&conn, 1, 112.0);
    conn.execute("DELETE FROM rincian_item WHERE uraian = 'Baru'", []).unwrap();
    let d = perubahan(&conn, a);
    assert_eq!((cari(&d, "Kertas").asal, cari(&d, "Baru").asal, cari(&d, "Tinta").asal), (Asal::Utama, Asal::Utama, Asal::Uji));
    terapkan_saran(&conn, a);
    assert_eq!((nilai("Kertas"), nilai("Baru"), nilai("Tinta"), nilai("Map")), (Some(112.0), None, None, Some(12.0)));
    assert_eq!(isi(&conn).ringkasan().total_pagu, 3600.0);
    assert!(terapkan::terapkan(&conn, a, &[]).is_err());
    assert!(terapkan::terapkan(&conn, a, &["item:9999".into()]).unwrap_err().contains("Buka ulang"));
    sehat(&conn);
}

#[test]
fn terapkan_sub_kegiatan_utuh_bersama_itemnya() {
    let conn = db_isi();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    kegiatan::hapus_anggaran_sub_kegiatan(&conn, 1).unwrap();
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    let baru = rincian::tambah_rincian_item(&conn, item_baru(1, 7.0)).unwrap();
    // Item yang ditambahkan di utama membuat penghapusan sub kegiatannya perlu diputuskan sendiri
    let d = perubahan(&conn, a);
    assert!(d.semua().all(|p| !p.disarankan));
    let tanpa_baru = pilih(&d, |p| p.kunci != format!("item:{baru}"));
    assert!(terapkan::terapkan(&conn, a, &tanpa_baru).unwrap_err().contains("tidak bisa dihapus"));
    rincian::hapus_rincian_item(&conn, baru).unwrap();
    assert_eq!(terapkan_saran(&conn, a), HasilMuat::default());
    assert_eq!(isi(&conn).sub_kegiatan.len(), 1);

    // Sebaliknya: sub kegiatan yang hanya ada di uji coba
    let b = rk::buat_uji_coba(&conn, 1, "B", None).unwrap();
    let rekam_awal = rk::get_rekam(&conn, 1).unwrap().last().unwrap().id;
    rk::pulihkan_rekam(&conn, rekam_awal).unwrap();
    let isi_b = isi(&conn);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    let hanya_item = pilih(&perubahan(&conn, b), |p| p.kunci.starts_with("item:"));
    assert!(terapkan::terapkan(&conn, b, &hanya_item).unwrap_err().contains("harus ikut dipilih"));
    terapkan_saran(&conn, b);
    assert_eq!(isi(&conn), isi_b);
    sehat(&conn);
}

#[test]
fn hapus_item_terealisasi_tidak_disarankan() {
    let conn = db_isi();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    rincian::hapus_rincian_item(&conn, 2).unwrap();
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    rincian::update_realisasi(&conn, 1, 5.0).unwrap();
    rincian::update_realisasi(&conn, 2, 50.0).unwrap();
    let d = perubahan(&conn, a);
    assert_eq!(d.semua().count(), 1); // realisasi sendiri bukan perubahan
    assert_eq!((d.semua().next().unwrap().disarankan, d.semua().next().unwrap().realisasi), (false, 50.0));
}

#[test]
fn impor_ulang_tidak_menggandakan_item() {
    let conn = db_isi();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 50.0);
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    // Rincian yang sama diimpor ulang: semua id baris berganti
    conn.execute_batch("
        INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (11, 1, 1);
        INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, sumber_dana_id) VALUES (11, 11, 'x', 1);
        INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (11, 11, 'x');
        UPDATE rincian_item SET id = 11, rincian_keterangan_id = 11 WHERE id = 1;
        DELETE FROM rincian_keterangan WHERE id = 1; DELETE FROM rincian_pengelompokan WHERE id = 1; DELETE FROM rincian_rekening WHERE id = 1;
    ").unwrap();
    let d = perubahan(&conn, a);
    let p: Vec<_> = d.semua().collect();
    assert_eq!((p.len(), p[0].jenis, p[0].asal, p[0].kunci.as_str()), (1, "ubah", Asal::Uji, "item:11"));
    terapkan_saran(&conn, a);
    assert_eq!(isi(&conn).semua_item().map(|i| (i.id, i.harga)).collect::<Vec<_>>(), [(11, 50.0), (2, 200.0)]);
    assert_eq!(perubahan(&conn, a).semua().count(), 0);
}

#[test]
fn uji_coba_dari_uji_coba_membawa_perubahan_induknya() {
    let conn = db_isi();
    rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 50.0);
    let b = rk::buat_uji_coba(&conn, 1, "B", None).unwrap();
    harga(&conn, 2, 60.0);
    let isi_b = isi(&conn);
    let d = perubahan(&conn, b);
    assert!(d.semua().count() == 2 && d.semua().all(|p| p.asal == Asal::Uji));
    // Melihat daftar dari dalam uji coba tidak memindahkan perencana
    assert_eq!(rk::uji_coba_aktif(&conn, 1).unwrap(), Some(b));
    assert_eq!(isi(&conn), isi_b);
    terapkan_saran(&conn, b);
    assert_eq!(isi(&conn), isi_b);
    sehat(&conn);
}

#[test]
fn migrasi_18_tidak_mengubah_isi_yang_ada() {
    let conn = db_isi();
    let tetap = |conn: &Connection| -> Vec<String> {
        ["SELECT id || nama || data_json || updated_at || COALESCE(rekam_dasar_id, '') FROM uji_coba",
         "SELECT id || COALESCE(pesan, '') || data_json || COALESCE(induk_id, '') FROM rekam",
         "SELECT id || jenis || data_json || rekam_id || perda_nomor FROM penetapan",
         "SELECT id || COALESCE(isi_utama_json, '') || COALESCE(uji_coba_aktif_id, '') FROM anggaran",
         "SELECT id || uraian || harga || volume || COALESCE(shs_id, '') || realisasi FROM rincian_item"]
            .iter()
            .flat_map(|q| conn.prepare(q).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect::<Vec<_>>())
            .collect()
    };
    anggaran::tetapkan(&conn, tag("APBD", None, dasar())).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    harga(&conn, 1, 50.0);
    let b = rk::buat_uji_coba(&conn, 1, "B", None).unwrap();
    harga(&conn, 2, 60.0);
    conn.execute("INSERT INTO uji_coba (anggaran_id, nama, data_json) SELECT anggaran_id, 'C', data_json FROM uji_coba WHERE id = ?1", [a]).unwrap();
    conn.execute_batch("ALTER TABLE uji_coba DROP COLUMN dasar_json; DELETE FROM migrasi WHERE versi >= 18;").unwrap();
    let sebelum = tetap(&conn);

    siapkan(&conn, None).unwrap();
    assert_eq!(tetap(&conn), sebelum);
    assert_eq!(perubahan(&conn, b).semua().filter(|p| p.asal == Asal::Uji).count(), 2);
    // Rekam dasarnya tidak ada: semua ditanyakan, tidak ada yang dipilihkan
    let c = perubahan(&conn, b + 1);
    assert!(!c.dasar_diketahui && c.semua().count() == 1 && c.semua().all(|p| p.asal == Asal::Keduanya && !p.disarankan));
    sehat(&conn);
}

#[test]
fn terapkan_sumber_dana_dan_jenis_kelompok() {
    let conn = db_isi();
    conn.execute("INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (2, 1, 'PAD', 'PAD')", []).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    rincian::ubah_rincian_pengelompokan(&conn, 1, "x", "pemaketan", Some(2)).unwrap();
    rincian::ubah_rincian_pengelompokan(&conn, 2, " y baru ", "pengelompokan", Some(1)).unwrap();
    assert!(rincian::ubah_rincian_pengelompokan(&conn, 1, " ", "pengelompokan", None).is_err());
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    // Kelompok 2 juga berubah di anggaran utama, jadi harus diputuskan sendiri
    rincian::ubah_rincian_pengelompokan(&conn, 2, "y", "pengelompokan", Some(2)).unwrap();

    let d = perubahan(&conn, a);
    assert_eq!(d.semua().count(), 2);
    let x = cari(&d, "x");
    assert_eq!((x.kunci.as_str(), x.asal, x.disarankan), ("kelompok:1", Asal::Uji, true));
    assert_eq!(x.perubahan, ["jenis pengelompokan belanja → paket pekerjaan", "sumber dana DAU → PAD"]);
    assert_eq!(x.nilai_utama, x.nilai_uji);
    let y = cari(&d, "y");
    assert_eq!((y.asal, y.disarankan), (Asal::Keduanya, false));
    assert_eq!(y.perubahan, ["nama \"y\" → \"y baru\"", "sumber dana PAD → DAU"]);
    assert_eq!(y.di_utama, ["sumber dana (belum diisi) → PAD"]);

    let kelompok = || -> Vec<_> {
        isi(&conn).sub_kegiatan.into_iter().flat_map(|s| s.rekening).flat_map(|r| r.pengelompokan)
            .map(|p| (p.id, p.label, p.jenis, p.sumber_dana_id, p.keterangan[0].item.len())).collect()
    };
    let teks = |s: &str| s.to_string();
    terapkan_saran(&conn, a);
    assert_eq!(kelompok(), [(1, teks("x"), teks("pemaketan"), Some(2), 1), (2, teks("y"), teks("pengelompokan"), Some(2), 1)]);
    let sisa = perubahan(&conn, a);
    assert_eq!(sisa.semua().map(|p| p.kunci.as_str()).collect::<Vec<_>>(), ["kelompok:2"]);
    terapkan_semua(&conn, a).unwrap();
    assert_eq!(kelompok()[1], (2, teks("y baru"), teks("pengelompokan"), Some(1), 1));
    assert_eq!(perubahan(&conn, a).semua().count(), 0);
    sehat(&conn);
}

#[test]
fn sumber_dana_dikenali_walaupun_rincian_diimpor_ulang() {
    let conn = db_isi();
    conn.execute("INSERT INTO sumber_dana (id, tahun_anggaran_id, kode, nama) VALUES (2, 1, 'PAD', 'PAD')", []).unwrap();
    let a = rk::buat_uji_coba(&conn, 1, "A", None).unwrap();
    rincian::ubah_rincian_pengelompokan(&conn, 1, "x", "pengelompokan", Some(2)).unwrap();
    rk::pindah_uji_coba(&conn, 1, None).unwrap();
    conn.execute_batch("
        INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label, sumber_dana_id) VALUES (11, 1, 'x', 1);
        UPDATE rincian_keterangan SET rincian_pengelompokan_id = 11 WHERE id = 1;
        DELETE FROM rincian_pengelompokan WHERE id = 1;
    ").unwrap();
    let d = perubahan(&conn, a);
    assert_eq!(d.semua().map(|p| (p.kunci.as_str(), p.asal)).collect::<Vec<_>>(), [("kelompok:11", Asal::Uji)]);
    terapkan_saran(&conn, a);
    assert_eq!(angka(&conn, "SELECT sumber_dana_id FROM rincian_pengelompokan WHERE id = 11"), 2);
    assert_eq!(perubahan(&conn, a).semua().count(), 0);
}
