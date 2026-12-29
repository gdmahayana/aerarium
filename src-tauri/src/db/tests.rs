use super::*;
use crate::commands::bandingkan::{bandingkan, Sumber};
use crate::commands::{anggaran, rincian, ruang_kerja, tahun_anggaran};
use crate::models::rincian::TambahRincianItemInput;

const SKEMA_V043: &str = include_str!("testdata/skema_v0.4.3.sql");
/// Dibuat dengan menjalankan build lokal Desember 2026 pada data karangan.
const LOKAL_V11: &str = include_str!("testdata/lokal_v11.sql");
const SKEMA_V020: &str = include_str!("testdata/skema_v0.2.0.sql");

/// Dua tahun: RKA dan DPA di 2026, Kertas Kerja di 2027. Hanya DPA (dokumen 2) dan
/// Kertas Kerja (dokumen 3) yang merupakan dokumen terakhir di tahunnya.
const DATA_LAMA: &str = "
    INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2026, 1), (2, 2027, 0);
    INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'Program');
    INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'Kegiatan');
    INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'Sub A'), (2, 1, 'B', 'Sub B');
    INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1', 'Belanja', 1);
    INSERT INTO dokumen (id, tahun_anggaran_id, jenis, status, nomor_se, tanggal_se) VALUES
        (1, 1, 'RKA-SKPD', 'ditetapkan', 'SE-1', '2025-08-01'),
        (2, 1, 'DPA-SKPD', 'ditetapkan', NULL, NULL),
        (3, 2, 'Kertas Kerja', 'draft', NULL, NULL);
    INSERT INTO salinan_final (dokumen_id, label, data_json) VALUES
        (1, 'RKA', '{\"sub_kegiatan\":[]}'), (2, 'DPA', '{\"sub_kegiatan\":[]}');
    INSERT INTO dokumen_sub_kegiatan (id, dokumen_id, master_sub_kegiatan_id, pagu) VALUES
        (1, 1, 1, 100), (2, 1, 2, 200), (3, 2, 1, 300), (4, 2, 2, 400), (5, 3, 2, 500);
    INSERT INTO rincian_rekening (id, dokumen_sub_kegiatan_id, rekening_id) VALUES (1,1,1), (2,2,1), (3,3,1), (4,4,1), (5,5,1);
    INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1,1,'x'), (2,2,'x'), (3,3,'x'), (4,4,'x'), (5,5,'x');
    INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1,1,'x'), (2,2,'x'), (3,3,'x'), (4,4,'x'), (5,5,'x');
    INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, harga) VALUES
        (1,1,'item-1','bh',10), (2,2,'item-2','bh',20), (3,3,'item-3','bh',30), (4,4,'item-4','bh',40), (5,5,'item-5','bh',50);
    INSERT INTO jejak_rekam (dokumen_id, entitas, entitas_id, aksi) VALUES (1, 'dokumen', 1, 'tetapkan');
";

pub(super) fn db_v9() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    isi_v9(&conn);
    conn
}

fn isi_v9(conn: &Connection) {
    conn.execute_batch(SKEMA_V043).unwrap();
    conn.execute_batch("INSERT INTO migrasi (versi, deskripsi) VALUES (6,'6'), (7,'7'), (8,'8'), (9,'9');").unwrap();
    conn.execute_batch(DATA_LAMA).unwrap();
}

pub(super) fn angka(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// (tahun, kode sub kegiatan, uraian item, pagu) untuk setiap item yang tersisa.
fn pemetaan(conn: &Connection) -> Vec<(i64, String, String, f64)> {
    conn.prepare(
        "SELECT ta.tahun, m.kode, ri.uraian, ask.pagu
         FROM rincian_item ri
         JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
         JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
         JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
         JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
         JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
         JOIN anggaran a ON a.id = ask.anggaran_id
         JOIN tahun_anggaran ta ON ta.id = a.tahun_anggaran_id
         ORDER BY ri.id",
    )
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
    .unwrap()
    .collect::<Result<_>>()
    .unwrap()
}

fn pemetaan_benar() -> Vec<(i64, String, String, f64)> {
    vec![
        (2026, "A".into(), "item-3".into(), 300.0),
        (2026, "B".into(), "item-4".into(), 400.0),
        (2027, "B".into(), "item-5".into(), 500.0),
    ]
}

/// Nama tabel beserta kolomnya, untuk membandingkan dua skema.
fn bentuk(conn: &Connection) -> Vec<(String, String)> {
    conn.prepare(
        "SELECT t.name, group_concat(k.name || ':' || k.type || ':' || k.\"notnull\")
         FROM sqlite_master t JOIN pragma_table_info(t.name) k
         WHERE t.type = 'table' AND t.name NOT LIKE 'sqlite_%'
         GROUP BY t.name ORDER BY t.name",
    )
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
    .unwrap()
    .collect::<Result<_>>()
    .unwrap()
}

pub(super) fn item_baru(rincian_keterangan_id: i64, harga: f64) -> TambahRincianItemInput {
    TambahRincianItemInput {
        rincian_keterangan_id,
        shs_id: None,
        uraian: "baru".into(),
        spesifikasi: None,
        volume: 1.0,
        satuan: "bh".into(),
        koef2: None,
        satuan2: None,
        koef3: None,
        satuan3: None,
        koef4: None,
        satuan4: None,
        harga,
        ppn: None,
        urutan: None,
    }
}

pub(super) fn db_baru() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    siapkan(&conn, None).unwrap();
    conn
}

#[test]
fn database_baru_langsung_versi_terbaru() {
    let conn = db_baru();
    assert_eq!(angka(&conn, "SELECT MAX(versi) FROM migrasi"), migrasi::VERSI_TERBARU);
    assert_eq!(migrasi::DAFTAR.last().unwrap().versi, migrasi::VERSI_TERBARU);
    siapkan(&conn, None).unwrap();
}

#[test]
fn upgrade_v9_menjalankan_v10_dan_memetakan_rincian_dengan_benar() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();

    assert_eq!(pemetaan(&conn), pemetaan_benar());
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rincian_item"), 3);
    assert_eq!(jumlah_relasi_rusak(&conn).unwrap(), 0);
    assert_eq!(bentuk(&conn), bentuk(&db_baru()));
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM penetapan WHERE jenis = 'DPA'"), 1);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM surat_edaran"), 1);

    // Dibuka lagi: tidak ada yang berubah
    siapkan(&conn, None).unwrap();
    assert_eq!(pemetaan(&conn), pemetaan_benar());
}

#[test]
fn semua_dokumen_lama_tersimpan_utuh_di_arsip() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM arsip_dokumen"), 3);
    let json: String = conn
        .query_row("SELECT data_json FROM arsip_dokumen WHERE dokumen_id_lama = 1", [], |r| r.get(0))
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(data["dokumen"][0]["jenis"], "RKA-SKPD");
    assert_eq!(data["salinan_final"][0]["label"], "RKA");
    assert_eq!(data["sub_kegiatan"][1]["kode"], "B");
    let item: Vec<_> = data["rincian_item"].as_array().unwrap().iter().map(|i| i["uraian"].clone()).collect();
    assert_eq!(item, ["item-1", "item-2"]);
}

#[test]
fn versi_10_yang_tercatat_tapi_belum_jalan_tetap_dimigrasikan() {
    // Keadaan setelah build refactor awal membuka database v0.4.x
    let conn = db_v9();
    schema::create_tables(&conn).unwrap();
    conn.execute_batch("
        INSERT INTO migrasi (versi, deskripsi) VALUES (10, 'x');
        INSERT INTO anggaran (tahun_anggaran_id, tahap) VALUES (2, 'rka');
    ").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(pemetaan(&conn), pemetaan_benar());
    // Isian yang sempat dibuat di build itu tidak hilang
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM anggaran WHERE tahap = 'rka'"), 1);
}

#[test]
fn item_bisa_ditambah_dan_dihapus_setelah_migrasi() {
    let conn = db_v9();
    conn.execute_batch("
        INSERT INTO pagu_indikatif (id, dokumen_id, uraian, pagu) VALUES (1, 3, 'alokasi', 50);
        UPDATE rincian_item SET pagu_indikatif_id = 1 WHERE id = 5;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    let id = rincian::tambah_rincian_item(&conn, item_baru(5, 1.0)).unwrap();
    rincian::hapus_rincian_item(&conn, id).unwrap();
}

#[test]
fn v11_memperbaiki_database_yang_sudah_di_versi_10() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();
    conn.execute_batch("
        PRAGMA foreign_keys = OFF;
        ALTER TABLE rincian_item ADD COLUMN pagu_indikatif_id INTEGER REFERENCES pagu_indikatif(id) ON DELETE SET NULL;
        DELETE FROM migrasi WHERE versi >= 11;
        PRAGMA foreign_keys = ON;
    ").unwrap();
    assert!(rincian::tambah_rincian_item(&conn, item_baru(5, 1.0)).is_err());
    siapkan(&conn, None).unwrap();
    rincian::tambah_rincian_item(&conn, item_baru(5, 1.0)).unwrap();
    assert_eq!(pemetaan(&conn)[..3], pemetaan_benar());
}

#[test]
fn upgrade_dari_v020() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SKEMA_V020).unwrap();
    conn.execute_batch(DATA_LAMA).unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(pemetaan(&conn), pemetaan_benar());
    assert_eq!(bentuk(&conn), bentuk(&db_baru()));
}

#[test]
fn sub_kegiatan_ganda_digabung_tanpa_kehilangan_pagu() {
    let conn = db_v9();
    conn.execute_batch("
        INSERT INTO dokumen_sub_kegiatan (id, dokumen_id, master_sub_kegiatan_id, pagu) VALUES (6, 3, 2, 25);
        INSERT INTO rincian_rekening (id, dokumen_sub_kegiatan_id, rekening_id) VALUES (6, 6, 1);
    ").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(angka(&conn, "SELECT CAST(pagu AS INTEGER) FROM anggaran_sub_kegiatan ask
        JOIN anggaran a ON a.id = ask.anggaran_id WHERE a.tahun_anggaran_id = 2"), 525);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rincian_rekening"), 4);
}

#[test]
fn migrasi_gagal_tidak_mengubah_apa_pun() {
    let conn = db_v9();
    // Tabrakan nama membuat langkah terakhir penggantian rincian_rekening gagal
    conn.execute_batch("CREATE TABLE jejak_rekam_new (id INTEGER);").unwrap();
    assert!(siapkan(&conn, None).is_err());
    assert_eq!(angka(&conn, "SELECT MAX(versi) FROM migrasi"), 9);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM dokumen"), 3);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rincian_item"), 5);
    assert!(!tabel_ada(&conn, "arsip_dokumen").unwrap());
}

#[test]
fn cadangan_dibuat_sebelum_migrasi_dan_tidak_menimpa() {
    let dir = std::env::temp_dir().join(format!("aerarium-uji-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("aerarium.db");
    std::fs::write(dir.join("aerarium.db.bak-v9"), "cadangan lama").unwrap();
    let conn = Connection::open(&path).unwrap();
    isi_v9(&conn);
    siapkan(&conn, Some(&path)).unwrap();
    siapkan(&conn, Some(&path)).unwrap();

    assert_eq!(std::fs::read_to_string(dir.join("aerarium.db.bak-v9")).unwrap(), "cadangan lama");
    let cadangan = Connection::open(dir.join("aerarium.db.bak-v9-2")).unwrap();
    assert_eq!(angka(&cadangan, "SELECT COUNT(*) FROM dokumen"), 3);
    assert_eq!(angka(&cadangan, "SELECT COUNT(*) FROM rincian_item"), 5);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    drop((conn, cadangan));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pagu_dashboard_tidak_berlipat() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();
    for _ in 0..2 {
        rincian::tambah_rincian_item(&conn, item_baru(3, 100.0)).unwrap();
    }
    // Pagu 300 + 400, rincian 30 + 100 + 100 + 40, dua sub kegiatan
    assert_eq!(anggaran::get_dashboard_summary(&conn, 1).unwrap(), (700.0, 270.0, 2));
}

#[test]
fn tahun_kosong_bisa_dihapus_dan_tahun_berisi_ditolak() {
    let conn = db_v9();
    siapkan(&conn, None).unwrap();
    conn.execute_batch("
        INSERT INTO tahun_anggaran (id, tahun) VALUES (3, 2028);
        INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (3, 'DAU', 'DAU');
    ").unwrap();
    // Membuka halaman anggaran membuat baris anggaran kosong
    anggaran::get_or_create(&conn, 3).unwrap();
    tahun_anggaran::hapus(&conn, 3).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM tahun_anggaran WHERE id = 3"), 0);

    let pesan = tahun_anggaran::hapus(&conn, 1).unwrap_err();
    assert!(pesan.contains("2 sub kegiatan"), "{pesan}");
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM tahun_anggaran"), 2);
}

fn db_lokal() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(LOKAL_V11).unwrap();
    conn
}

fn rekam_mentah(conn: &Connection) -> Vec<(i64, String, String, String, String)> {
    conn.prepare("SELECT id, jenis, pesan, data_json, created_at FROM rekam ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .collect::<Result<_>>()
        .unwrap()
}

/// Bentuk skema tanpa memandang urutan kolom.
fn bentuk_urut(conn: &Connection) -> Vec<(String, Vec<String>)> {
    let urut = |(nama, kolom): (String, String)| {
        let mut kolom: Vec<String> = kolom.split(',').map(String::from).collect();
        kolom.sort();
        (nama, kolom)
    };
    bentuk(conn).into_iter().map(urut).collect()
}

#[test]
fn build_lokal_v11_dimigrasikan_tanpa_kehilangan_rekam() {
    let conn = db_lokal();
    let (awal, isi_awal) = (rekam_mentah(&conn), pemetaan(&conn));
    assert_eq!(awal.len(), 3);
    siapkan(&conn, None).unwrap();

    assert_eq!(angka(&conn, "SELECT MAX(versi) FROM migrasi"), migrasi::VERSI_TERBARU);
    assert_eq!(rekam_mentah(&conn), awal);
    assert_eq!(pemetaan(&conn), isi_awal);
    assert_eq!(bentuk_urut(&conn), bentuk_urut(&db_baru()));
    assert_eq!(jumlah_relasi_rusak(&conn).unwrap(), 0);
    // Migrasi 11 yang nomornya sempat terpakai ikut dijalankan
    assert!(!migrasi::kolom_ada(&conn, "rincian_item", "pagu_indikatif_id").unwrap());
    rincian::tambah_rincian_item(&conn, item_baru(2, 1.0)).unwrap();

    siapkan(&conn, None).unwrap();
    assert_eq!(rekam_mentah(&conn), awal);
}

#[test]
fn rekam_build_lokal_bisa_dipulihkan_dan_dibandingkan() {
    let conn = db_lokal();
    siapkan(&conn, None).unwrap();
    let rekam = ruang_kerja::get_rekam(&conn, 1).unwrap();
    assert_eq!((rekam[0].induk_id, rekam[2].induk_id), (Some(2), None));
    assert_eq!(rekam[0].tahap.as_deref(), Some("rka"));

    // Rekam 1 berharga 100.7, isi sekarang 555
    let hasil = bandingkan(&conn, Sumber::Rekam { id: 1 }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
    assert!(hasil.sampai_item);
    assert_eq!((hasil.ringkasan_item.tambah, hasil.ringkasan_item.hapus, hasil.ringkasan_item.ubah), (0, 0, 1));
    let dpa = bandingkan(&conn, Sumber::Penetapan { id: 2 }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
    assert!(dpa.sampai_item && dpa.ringkasan_item.ubah == 0);
    let lama = bandingkan(&conn, Sumber::Penetapan { id: 1 }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
    assert!(!lama.sampai_item);

    ruang_kerja::pulihkan_rekam(&conn, 1).unwrap();
    let isi = ruang_kerja::baca_isi(&conn, 1).unwrap();
    // Urutan item mengikuti saat direkam: Map (urutan 1) sebelum Kertas (urutan 2)
    let item: Vec<_> = isi.semua_item().map(|i| (i.uraian.as_str(), i.harga)).collect();
    assert_eq!(item, [("Map", 20.0), ("Kertas", 100.7), ("Honor", 200.0)]);
    let hasil = bandingkan(&conn, Sumber::Rekam { id: 1 }, Sumber::Sekarang { anggaran_id: 1 }).unwrap();
    assert!(hasil.sub_kegiatan.iter().all(|s| s["status"] == "sama"));
}

#[test]
fn rekam_bercabang_v13_mendapat_jenis_tanpa_kehilangan_cabang() {
    let conn = db_baru();
    conn.execute_batch("
        PRAGMA foreign_keys = OFF;
        DROP TABLE rekam;
        DROP TRIGGER penetapan_tidak_bisa_diubah;
        ALTER TABLE penetapan DROP COLUMN rekam_id;
        ALTER TABLE penetapan DROP COLUMN dasar_id;
        ALTER TABLE penetapan DROP COLUMN pergeseran_ke;
        ALTER TABLE penetapan DROP COLUMN persetujuan_json;
        CREATE TABLE rekam (
            id INTEGER PRIMARY KEY AUTOINCREMENT, anggaran_id INTEGER NOT NULL, uji_coba_id INTEGER,
            induk_id INTEGER, pesan TEXT, otomatis INTEGER NOT NULL DEFAULT 0, data_json TEXT NOT NULL,
            total_pagu REAL NOT NULL DEFAULT 0, total_rincian REAL NOT NULL DEFAULT 0,
            jumlah_sub_kegiatan INTEGER NOT NULL DEFAULT 0, jumlah_item INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id), FOREIGN KEY (uji_coba_id) REFERENCES uji_coba(id),
            FOREIGN KEY (induk_id) REFERENCES rekam(id) ON DELETE SET NULL);
        INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
        INSERT INTO rekam (id, anggaran_id, pesan, otomatis, data_json) VALUES (4, 1, 'dasar', 1, '{\"sub_kegiatan\":[]}');
        INSERT INTO uji_coba (id, anggaran_id, nama, rekam_dasar_id, data_json) VALUES (1, 1, 'A', 4, '{\"sub_kegiatan\":[]}');
        INSERT INTO rekam (id, anggaran_id, uji_coba_id, induk_id, data_json) VALUES (7, 1, 1, 4, '{\"sub_kegiatan\":[]}');
        DELETE FROM migrasi WHERE versi >= 14;
        PRAGMA foreign_keys = ON;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    let r = ruang_kerja::get_rekam(&conn, 1).unwrap();
    assert_eq!((r[0].id, r[0].uji_coba_id, r[0].induk_id, r[0].jenis.as_str()), (7, Some(1), Some(4), "manual"));
    assert_eq!((r[1].id, r[1].jenis.as_str()), (4, "otomatis"));
    assert_eq!(angka(&conn, "SELECT rekam_dasar_id FROM uji_coba"), 4);
    assert_eq!(bentuk(&conn), bentuk(&db_baru()));
}

#[test]
fn harga_yang_tercatat_sebagai_rekening_dihapus_kecuali_yang_dipakai() {
    let conn = db_baru();
    conn.execute_batch("
        INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
        INSERT INTO master_program (id, kode, uraian) VALUES (1, '1', 'P');
        INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '1.1', 'K');
        INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, '1.1.1', 'S');
        INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id) VALUES (1, 1, 1);
        INSERT INTO rekening (id, kode, uraian, level) VALUES
            (900, '45000', 'Belanja', 1), (901, '1234.5', 'Kelompok 1234.5', 2), (902, 'Harga Satuan (Rp)', 'Belanja', 1),
            (903, '5.9', 'Kelompok 5.9', 2), (904, '7500', 'Belanja', 1), (905, '8400', 'Nama sendiri', 1);
        INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 904);
        DELETE FROM migrasi WHERE versi >= 16;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rekening WHERE id IN (900, 901, 902)"), 0);
    assert_eq!(angka(&conn, "SELECT COUNT(*) FROM rekening WHERE id IN (903, 904, 905)"), 3);
}

#[test]
fn penetapan_v16_dipertahankan_dan_bisa_dilengkapi() {
    let conn = db_baru();
    conn.execute_batch("
        PRAGMA foreign_keys = OFF;
        DROP TABLE penetapan;
        CREATE TABLE penetapan (
            id INTEGER PRIMARY KEY AUTOINCREMENT, anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL CHECK(jenis IN ('DPA','DPPA')), nomor TEXT, tanggal TEXT, surat_edaran_id INTEGER,
            data_json TEXT NOT NULL, created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            rekam_id INTEGER REFERENCES rekam(id),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id), FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id));
        INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2027);
        INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
        INSERT INTO rekam (id, anggaran_id, jenis, data_json) VALUES (3, 1, 'penetapan', '{\"sub_kegiatan\":[]}');
        INSERT INTO penetapan VALUES (5, 1, 'DPA', '900/1', NULL, NULL, '{\"sub_kegiatan\":[]}', '2026-12-20 01:02:03', 3);
        DELETE FROM migrasi WHERE versi >= 17;
        PRAGMA foreign_keys = ON;
    ").unwrap();
    siapkan(&conn, None).unwrap();
    assert_eq!(bentuk(&conn), bentuk(&db_baru()));
    let p = crate::commands::anggaran::get_penetapan(&conn, 1).unwrap().remove(0);
    assert_eq!((p.id, p.rekam_id, p.dasar.nomor.as_deref(), p.created_at.as_str()), (5, Some(3), Some("900/1"), "2026-12-20 01:02:03"));
    assert_eq!(p.kurang.len(), 5);
    let s = |t: &str| Some(t.to_string());
    let lengkap = crate::commands::anggaran::perbaiki_dasar_hukum(&conn, 5, crate::models::anggaran::DasarHukum {
        tanggal: s("2027-01-04"), perda_nomor: s("9"), perda_tanggal: s("2026-12-30"),
        perkada_nomor: s("55"), perkada_tanggal: s("2026-12-30"), ..p.dasar
    }).unwrap();
    assert!(lengkap.kurang.is_empty());
}

/// Database v0.4.x yang dibuka build refactor awal, lalu hanya `rincian_rekening` yang
/// diperbaiki dengan tangan. Migrasi 10 tercatat tetapi tidak pernah dijalankan.
fn db_diperbaiki_sebagian() -> Connection {
    let conn = db_v9();
    conn.execute_batch("
        DELETE FROM rincian_item; DELETE FROM rincian_keterangan; DELETE FROM rincian_pengelompokan;
        DROP TABLE rincian_rekening;
    ").unwrap();
    schema::create_tables(&conn).unwrap();
    conn.execute_batch("
        INSERT INTO migrasi (versi, deskripsi) VALUES (10, 'x');
        INSERT INTO anggaran (id, tahun_anggaran_id, tahap) VALUES (7, 1, 'rka');
        INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 7, 1, 100);
    ").unwrap();
    conn
}

#[test]
fn jejak_rekam_lama_disesuaikan_sehingga_tag_bisa_diberikan() {
    let conn = db_diperbaiki_sebagian();
    siapkan(&conn, None).unwrap();

    let se = anggaran::buat_surat_edaran(&conn, crate::models::anggaran::BuatSuratEdaranInput {
        anggaran_id: 7,
        jenis: "normal".into(),
        nomor: "SE-9".into(),
        tanggal: "2026-12-29".into(),
        catatan: None,
    }).unwrap();
    let tag = anggaran::tetapkan(&conn, crate::models::anggaran::TetapkanInput {
        anggaran_id: 7,
        jenis: "RKA".into(),
        rekam_id: None,
        dasar: crate::models::anggaran::DasarHukum { surat_edaran_id: Some(se.id), ..Default::default() },
    }).unwrap();
    assert_eq!(angka(&conn, "SELECT entitas_id FROM jejak_rekam WHERE aksi = 'tetapkan' AND entitas = 'penetapan'"), tag.id);

    // Catatan lama pindah ke anggaran tahunnya
    assert_eq!(angka(&conn, "SELECT anggaran_id FROM jejak_rekam WHERE entitas = 'dokumen'"), 7);
    // Tidak ada tabel lain yang masih berbentuk lama
    let sekarang = bentuk_urut(&conn);
    for tabel in bentuk_urut(&db_baru()) {
        assert!(sekarang.contains(&tabel), "{} masih berbentuk lama", tabel.0);
    }
}
