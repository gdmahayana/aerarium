use super::tests::{angka, db_v9};
use super::*;
use crate::commands::cadangan::{atur_otomatis, cadangkan, info, jalankan_otomatis, otomatis, periksa, pulihkan, terakhir};

/// Folder uji berisi database hidup dengan satu tahun anggaran; terhapus sendiri di akhir uji.
struct Uji {
    dir: PathBuf,
    db: PathBuf,
}

impl Uji {
    fn baru(nama: &str) -> (Self, Connection) {
        let dir = std::env::temp_dir().join(format!("aerarium-cadangan-{nama}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("aerarium.db");
        let conn = Connection::open(&db).unwrap();
        siapkan(&conn, Some(&db)).unwrap();
        isi_tahun(&conn, 2027);
        (Self { dir, db }, conn)
    }

    fn file(&self) -> Vec<String> {
        let mut nama: Vec<_> = std::fs::read_dir(&self.dir)
            .unwrap()
            .map(|b| b.unwrap().file_name().into_string().unwrap())
            .collect();
        nama.sort();
        nama
    }
}

impl Drop for Uji {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn isi_tahun(conn: &Connection, tahun: i64) {
    conn.execute("INSERT INTO tahun_anggaran (tahun, aktif) VALUES (?1, 0)", [tahun]).unwrap();
}

fn tahun(conn: &Connection) -> Vec<i64> {
    let mut s = conn.prepare("SELECT tahun FROM tahun_anggaran ORDER BY tahun").unwrap();
    s.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

#[test]
fn cadangan_mengembalikan_isi_dan_menyimpan_isi_sebelumnya() {
    let (uji, mut conn) = Uji::baru("pulang-pergi");
    let tujuan = uji.dir.join("cadangan 'saya'.db");
    assert!(terakhir(&uji.db).is_none());
    let catat = cadangkan(&conn, &uji.db, &tujuan).unwrap();
    assert_eq!(terakhir(&uji.db), Some(catat));

    isi_tahun(&conn, 2028);
    let isi = periksa(&tujuan, &uji.db).unwrap();
    assert_eq!(isi.tahun.iter().map(|t| t.tahun).collect::<Vec<_>>(), [2027]);
    assert_eq!(tahun(&conn), [2027, 2028], "periksa tidak mengubah data");

    let sebelum = pulihkan(&mut conn, &tujuan, &uji.db).unwrap();
    assert_eq!(tahun(&conn), [2027]);
    assert_eq!(tahun(&Connection::open(&uji.db).unwrap()), [2027]);
    assert_eq!(tahun(&Connection::open(&sebelum).unwrap()), [2027, 2028]);

    // Salinan otomatisnya terdaftar, dan bisa dipakai membatalkan pemulihan
    let salinan = info(&conn, &uji.db).unwrap().salinan;
    assert_eq!(salinan.len(), 1);
    assert_eq!((salinan[0].sebab, Path::new(&salinan[0].path)), ("pemulihan", sebelum.as_path()));
    pulihkan(&mut conn, &sebelum, &uji.db).unwrap();
    assert_eq!(tahun(&conn), [2027, 2028]);
    assert!(!uji.file().iter().any(|f| f.contains("sementara")), "{:?}", uji.file());
}

#[test]
fn cadangan_versi_lama_dimigrasikan_tanpa_mengubah_filenya() {
    let (uji, mut conn) = Uji::baru("versi-lama");
    let lama = uji.dir.join("lama.db");
    db_v9().execute("VACUUM INTO ?1", [lama.to_string_lossy()]).unwrap();

    let isi = periksa(&lama, &uji.db).unwrap();
    assert_eq!(isi.tahun.iter().map(|t| t.tahun).collect::<Vec<_>>(), [2027, 2026]);
    assert!(isi.tahun.iter().all(|t| t.jumlah_sub_kegiatan > 0 && t.jumlah_item > 0 && t.total_pagu > 0.0));
    pulihkan(&mut conn, &lama, &uji.db).unwrap();
    assert_eq!(tahun(&conn), [2026, 2027]);
    assert_eq!(angka(&conn, "SELECT MAX(versi) FROM migrasi"), VERSI_TERBARU);
    assert_eq!(angka(&Connection::open(&lama).unwrap(), "SELECT MAX(versi) FROM migrasi"), 9);
}

#[test]
fn file_yang_tidak_cocok_ditolak_dan_data_tetap() {
    let (uji, mut conn) = Uji::baru("ditolak");
    let teks = uji.dir.join("teks.db");
    std::fs::write(&teks, "bukan database").unwrap();
    let kosong = uji.dir.join("kosong.db");
    std::fs::write(&kosong, "").unwrap();
    let lain = uji.dir.join("lain.db");
    Connection::open(&lain).unwrap().execute_batch("CREATE TABLE migrasi (versi INTEGER);").unwrap();
    let baru = uji.dir.join("baru.db");
    cadangkan(&conn, &uji.db, &baru).unwrap();
    Connection::open(&baru)
        .unwrap()
        .execute("INSERT INTO migrasi (versi, deskripsi) VALUES (?1, 'nanti')", [VERSI_TERBARU + 1])
        .unwrap();
    let potong = uji.dir.join("potong.db");
    cadangkan(&conn, &uji.db, &potong).unwrap();
    let separuh = std::fs::read(&potong).unwrap();
    std::fs::write(&potong, &separuh[..separuh.len() / 2]).unwrap();

    let sebelum = uji.file();
    for file in [&teks, &kosong, &lain, &potong, &uji.db, &uji.dir.join("tidak-ada.db")] {
        assert!(periksa(file, &uji.db).is_err(), "{file:?}");
        assert!(pulihkan(&mut conn, file, &uji.db).is_err(), "{file:?}");
    }
    assert!(pulihkan(&mut conn, &baru, &uji.db).unwrap_err().contains("lebih baru"));
    assert_eq!(tahun(&conn), [2027]);
    assert_eq!(uji.file(), sebelum);
}

#[test]
fn cadangan_gagal_tidak_merusak_file_yang_ada() {
    let (uji, conn) = Uji::baru("gagal");
    assert!(cadangkan(&conn, &uji.db, &uji.db).is_err());
    assert!(cadangkan(&conn, &uji.db, &uji.dir.join("tidak-ada/cadangan.db")).is_err());
    assert_eq!(tahun(&conn), [2027]);
    assert!(terakhir(&uji.db).is_none());

    // Menyimpan ke nama yang sama mengganti isinya
    let tujuan = uji.dir.join("cadangan.db");
    cadangkan(&conn, &uji.db, &tujuan).unwrap();
    isi_tahun(&conn, 2028);
    cadangkan(&conn, &uji.db, &tujuan).unwrap();
    assert_eq!(tahun(&Connection::open(&tujuan).unwrap()), [2027, 2028]);
}

#[test]
fn pemulihan_batal_utuh_saat_database_dipakai() {
    let (uji, mut conn) = Uji::baru("sibuk");
    let tujuan = uji.dir.join("cadangan.db");
    cadangkan(&conn, &uji.db, &tujuan).unwrap();
    isi_tahun(&conn, 2028);
    conn.busy_timeout(std::time::Duration::ZERO).unwrap();
    let lain = Connection::open(&uji.db).unwrap();
    lain.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(pulihkan(&mut conn, &tujuan, &uji.db).is_err());
    lain.execute_batch("ROLLBACK").unwrap();
    assert_eq!(tahun(&conn), [2027, 2028]);
}

fn isi_folder(dir: &Path) -> Vec<String> {
    let mut nama: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|b| b.unwrap().file_name().into_string().unwrap())
        .collect();
    nama.sort();
    nama
}

#[test]
fn cadangan_harian_satu_file_per_hari_mengikuti_perubahan() {
    let (uji, conn) = Uji::baru("harian");
    assert_eq!(jalankan_otomatis(&conn, &uji.db).unwrap(), None, "mati sebelum dipilih foldernya");
    let folder = uji.dir.join("drive");
    std::fs::create_dir(&folder).unwrap();
    atur_otomatis(&uji.db, Some(folder.to_string_lossy().into_owned())).unwrap();

    let o = jalankan_otomatis(&conn, &uji.db).unwrap().unwrap();
    let file = PathBuf::from(o.file.clone().unwrap());
    assert_eq!((o.gagal, tahun(&Connection::open(&file).unwrap())), (None, vec![2027]));
    assert_eq!(terakhir(&uji.db).unwrap().path, file.to_string_lossy());

    // Tanpa perubahan filenya tidak ditulis ulang
    std::fs::write(&file, "penanda").unwrap();
    jalankan_otomatis(&conn, &uji.db).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "penanda");

    std::thread::sleep(std::time::Duration::from_millis(20));
    isi_tahun(&conn, 2028);
    jalankan_otomatis(&conn, &uji.db).unwrap();
    assert_eq!(tahun(&Connection::open(&file).unwrap()), [2027, 2028]);
    assert_eq!(isi_folder(&folder).len(), 1);

    atur_otomatis(&uji.db, None).unwrap();
    atur_otomatis(&uji.db, None).unwrap();
    assert_eq!(otomatis(&uji.db), None);
    assert!(file.exists());
}

#[test]
fn cadangan_harian_tidak_menimpa_milik_laptop_lain() {
    let (lama, conn_lama) = Uji::baru("laptop-lama");
    let (baru, conn_baru) = Uji::baru("laptop-baru");
    let folder = lama.dir.join("drive");
    std::fs::create_dir(&folder).unwrap();
    for db in [&lama.db, &baru.db] {
        atur_otomatis(db, Some(folder.to_string_lossy().into_owned())).unwrap();
    }
    isi_tahun(&conn_lama, 2028);
    let a = jalankan_otomatis(&conn_lama, &lama.db).unwrap().unwrap().file.unwrap();

    // Aerarium yang baru dipasang belum berisi apa-apa, jadi tidak mencadangkan
    conn_baru.execute("DELETE FROM tahun_anggaran", []).unwrap();
    assert_eq!(jalankan_otomatis(&conn_baru, &baru.db).unwrap().unwrap().file, None);
    isi_tahun(&conn_baru, 2030);
    let b = jalankan_otomatis(&conn_baru, &baru.db).unwrap().unwrap().file.unwrap();
    assert_ne!(a, b);
    assert_eq!(tahun(&Connection::open(a).unwrap()), [2027, 2028]);
    assert_eq!(tahun(&Connection::open(b).unwrap()), [2030]);
}

#[test]
fn cadangan_harian_menyisakan_30_tanggal_dan_file_lain() {
    let (uji, conn) = Uji::baru("lama-dihapus");
    let folder = uji.dir.join("drive");
    std::fs::create_dir(&folder).unwrap();
    for n in 1..=31 {
        std::fs::write(folder.join(format!("aerarium-otomatis-2026-01-{n:02}.db")), "").unwrap();
    }
    let lain = ["aerarium-otomatis-2020-01-01 penting.db", "cadangan-aerarium-2020-01-01-0800.db", "surat.docx"];
    for f in lain {
        std::fs::write(folder.join(f), "").unwrap();
    }
    atur_otomatis(&uji.db, Some(folder.to_string_lossy().into_owned())).unwrap();
    jalankan_otomatis(&conn, &uji.db).unwrap();

    let isi = isi_folder(&folder);
    assert_eq!(isi.len(), 30 + lain.len());
    assert!(lain.iter().all(|f| isi.iter().any(|i| i == f)));
    assert!(!isi.iter().any(|f| f == "aerarium-otomatis-2026-01-02.db"));
    assert!(isi.iter().any(|f| f == "aerarium-otomatis-2026-01-03.db"));
}

#[test]
fn cadangan_harian_yang_gagal_tercatat_sampai_berhasil() {
    let (uji, conn) = Uji::baru("folder-hilang");
    let folder = uji.dir.join("flashdisk");
    atur_otomatis(&uji.db, Some(folder.to_string_lossy().into_owned())).unwrap();
    assert!(jalankan_otomatis(&conn, &uji.db).unwrap().unwrap().gagal.is_some());
    assert!(otomatis(&uji.db).unwrap().gagal.is_some());
    assert!(!folder.exists(), "folder yang hilang tidak dibuat sendiri");

    std::fs::create_dir(&folder).unwrap();
    assert_eq!(jalankan_otomatis(&conn, &uji.db).unwrap().unwrap().gagal, None);
    assert_eq!(isi_folder(&folder).len(), 1);
}
