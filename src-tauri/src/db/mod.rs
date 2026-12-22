use rusqlite::{Connection, Result};
use std::path::PathBuf;

mod schema;

pub fn get_db_path() -> PathBuf {
    let mut path = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    path.push("aerarium");
    path.push("aerarium.db");
    path
}

pub fn run_migrations(conn: &Connection) -> Result<()> {
    // Cek versi migrasi tertinggi yang sudah diterapkan
    let versi_max: i64 = conn.query_row(
        "SELECT COALESCE(MAX(versi), 0) FROM migrasi",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    // Migrasi 5: tambah pagu_indikatif_id di rincian_item
    if versi_max < 5 {
        // Tambah kolom jika belum ada
        let _ = conn.execute_batch(
            "ALTER TABLE rincian_item ADD COLUMN pagu_indikatif_id INTEGER REFERENCES pagu_indikatif(id) ON DELETE SET NULL;"
        );
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (5, 'Tambah pagu_indikatif dan pagu_indikatif_id di rincian_item')",
            [],
        )?;
    }

    // Migrasi 6: tambah Perubahan DPA-SKPD dan Perubahan DPPA-SKPD ke CHECK constraint
    if versi_max < 6 {
        conn.execute_batch(r#"
            PRAGMA foreign_keys = OFF;

            CREATE TABLE IF NOT EXISTS dokumen_new (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tahun_anggaran_id INTEGER NOT NULL,
                jenis TEXT NOT NULL CHECK(jenis IN (
                    'Kertas Kerja','Pagu Indikatif','RKA-SKPD','DPA-SKPD','RKA-SKPD Perubahan','DPPA-SKPD',
                    'Perubahan DPA-SKPD','Perubahan DPPA-SKPD'
                )),
                versi INTEGER NOT NULL DEFAULT 1,
                nomor_se TEXT,
                tanggal_se TEXT,
                status TEXT NOT NULL CHECK(status IN (
                    'draft','konsep','ditetapkan','dikunci','diarsipkan'
                )) DEFAULT 'draft',
                asal_id INTEGER,
                asal_keterangan TEXT,
                catatan TEXT,
                ditetapkan_at TEXT,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id),
                FOREIGN KEY (asal_id) REFERENCES dokumen(id)
            );

            INSERT INTO dokumen_new SELECT * FROM dokumen;
            DROP TABLE dokumen;
            ALTER TABLE dokumen_new RENAME TO dokumen;

            PRAGMA foreign_keys = ON;
        "#)?;
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (6, 'Tambah Perubahan DPA-SKPD dan Perubahan DPPA-SKPD ke jenis dokumen')",
            [],
        )?;
    }

    // Migrasi 7: hapus Perubahan DPA-SKPD dan Perubahan DPPA-SKPD (istilah salah)
    if versi_max < 7 {
        conn.execute_batch(r#"
            PRAGMA foreign_keys = OFF;
            CREATE TABLE IF NOT EXISTS dokumen_new (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tahun_anggaran_id INTEGER NOT NULL,
                jenis TEXT NOT NULL CHECK(jenis IN (
                    'Kertas Kerja','Pagu Indikatif','RKA-SKPD','DPA-SKPD','RKA-SKPD Perubahan','DPPA-SKPD'
                )),
                versi INTEGER NOT NULL DEFAULT 1,
                nomor_se TEXT, tanggal_se TEXT,
                status TEXT NOT NULL CHECK(status IN (
                    'draft','konsep','ditetapkan','dikunci','diarsipkan'
                )) DEFAULT 'draft',
                asal_id INTEGER, asal_keterangan TEXT, catatan TEXT,
                ditetapkan_at TEXT,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id),
                FOREIGN KEY (asal_id) REFERENCES dokumen(id)
            );
            INSERT INTO dokumen_new SELECT * FROM dokumen
            WHERE jenis NOT IN ('Perubahan DPA-SKPD','Perubahan DPPA-SKPD');
            DROP TABLE dokumen;
            ALTER TABLE dokumen_new RENAME TO dokumen;
            PRAGMA foreign_keys = ON;
        "#)?;
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (7, 'Hapus jenis Perubahan DPA-SKPD dan Perubahan DPPA-SKPD')",
            [],
        )?;
    }

    // Migrasi 8: tambah tabel kode_barang dan shs_rekening
    if versi_max < 8 {
        conn.execute_batch(r#"
            CREATE TABLE IF NOT EXISTS kode_barang (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kode TEXT NOT NULL UNIQUE,
                uraian TEXT NOT NULL,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP
            );
            CREATE INDEX IF NOT EXISTS idx_kode_barang_kode ON kode_barang(kode);

            CREATE TABLE IF NOT EXISTS shs_rekening (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                shs_id INTEGER NOT NULL,
                kode_rekening TEXT NOT NULL,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (shs_id) REFERENCES shs(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_shs_rekening_shs ON shs_rekening(shs_id);
            CREATE INDEX IF NOT EXISTS idx_shs_rekening_kode ON shs_rekening(kode_rekening);
        "#)?;
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (8, 'Tambah tabel kode_barang dan shs_rekening')",
            [],
        )?;
    }

    // Migrasi 9: rekening di-populate otomatis saat import SHS
    if versi_max < 9 {
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (9, 'Rekening populate via import SHS')",
            [],
        )?;
    }

    // Migrasi 10: refactor arsitektur — anggaran menggantikan dokumen
    if versi_max < 10 {
        conn.execute_batch(r#"
            PRAGMA foreign_keys = OFF;

            CREATE TABLE IF NOT EXISTS anggaran (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tahun_anggaran_id INTEGER NOT NULL UNIQUE,
                tahap TEXT NOT NULL DEFAULT 'bebas'
                    CHECK(tahap IN ('bebas','ppas','rka','perubahan')),
                catatan TEXT,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
            );

            INSERT OR IGNORE INTO anggaran (tahun_anggaran_id, tahap, created_at)
            SELECT DISTINCT tahun_anggaran_id, 'bebas', MIN(created_at)
            FROM dokumen GROUP BY tahun_anggaran_id;

            CREATE TABLE IF NOT EXISTS surat_edaran (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_id INTEGER NOT NULL,
                jenis TEXT NOT NULL DEFAULT 'normal'
                    CHECK(jenis IN ('normal','perubahan')),
                nomor TEXT NOT NULL,
                tanggal TEXT NOT NULL,
                catatan TEXT,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (anggaran_id) REFERENCES anggaran(id)
            );

            INSERT OR IGNORE INTO surat_edaran (anggaran_id, jenis, nomor, tanggal, created_at)
            SELECT a.id,
                CASE WHEN d.jenis LIKE '%Perubahan%' THEN 'perubahan' ELSE 'normal' END,
                COALESCE(d.nomor_se, '(tidak diketahui)'),
                COALESCE(d.tanggal_se, d.created_at),
                d.created_at
            FROM dokumen d
            JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
            WHERE d.nomor_se IS NOT NULL;

            CREATE TABLE IF NOT EXISTS penetapan (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_id INTEGER NOT NULL,
                jenis TEXT NOT NULL CHECK(jenis IN ('DPA','DPPA')),
                nomor TEXT,
                tanggal TEXT,
                surat_edaran_id INTEGER,
                data_json TEXT NOT NULL,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
                FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id)
            );

            INSERT OR IGNORE INTO penetapan (anggaran_id, jenis, data_json, created_at)
            SELECT a.id,
                CASE WHEN d.jenis = 'DPA-SKPD' THEN 'DPA' ELSE 'DPPA' END,
                sf.data_json, sf.created_at
            FROM salinan_final sf
            JOIN dokumen d ON d.id = sf.dokumen_id
            JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
            WHERE d.jenis IN ('DPA-SKPD','DPPA-SKPD');

            CREATE TABLE IF NOT EXISTS anggaran_sub_kegiatan (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_id INTEGER NOT NULL,
                master_sub_kegiatan_id INTEGER NOT NULL,
                pagu REAL NOT NULL DEFAULT 0,
                sumber_dana_id INTEGER,
                lokasi TEXT,
                waktu_pelaksanaan TEXT,
                keluaran TEXT,
                target_keluaran TEXT,
                bebas_shs INTEGER NOT NULL DEFAULT 0,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(anggaran_id, master_sub_kegiatan_id),
                FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
                FOREIGN KEY (master_sub_kegiatan_id) REFERENCES master_sub_kegiatan(id),
                FOREIGN KEY (sumber_dana_id) REFERENCES sumber_dana(id)
            );

            INSERT OR IGNORE INTO anggaran_sub_kegiatan
                (anggaran_id, master_sub_kegiatan_id, pagu, sumber_dana_id,
                 lokasi, waktu_pelaksanaan, keluaran, target_keluaran, bebas_shs, created_at)
            SELECT a.id, dsk.master_sub_kegiatan_id, dsk.pagu, dsk.sumber_dana_id,
                dsk.lokasi, dsk.waktu_pelaksanaan, dsk.keluaran, dsk.target_keluaran,
                dsk.bebas_shs, dsk.created_at
            FROM dokumen_sub_kegiatan dsk
            JOIN dokumen d ON d.id = dsk.dokumen_id
            JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
            WHERE d.id = (
                SELECT MAX(d2.id) FROM dokumen d2
                WHERE d2.tahun_anggaran_id = d.tahun_anggaran_id
            );

            CREATE TABLE IF NOT EXISTS rincian_rekening_new (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_sub_kegiatan_id INTEGER NOT NULL,
                rekening_id INTEGER NOT NULL,
                urutan INTEGER NOT NULL DEFAULT 0,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (anggaran_sub_kegiatan_id) REFERENCES anggaran_sub_kegiatan(id),
                FOREIGN KEY (rekening_id) REFERENCES rekening(id)
            );

            INSERT INTO rincian_rekening_new (id, anggaran_sub_kegiatan_id, rekening_id, urutan, created_at)
            SELECT rr.id, rr.dokumen_sub_kegiatan_id, rr.rekening_id, rr.urutan, rr.created_at
            FROM rincian_rekening rr;

            DROP TABLE rincian_rekening;
            ALTER TABLE rincian_rekening_new RENAME TO rincian_rekening;

            CREATE TABLE IF NOT EXISTS jejak_rekam_new (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_id INTEGER NOT NULL,
                entitas TEXT NOT NULL,
                entitas_id INTEGER NOT NULL,
                aksi TEXT NOT NULL,
                nilai_lama TEXT,
                nilai_baru TEXT,
                pesan TEXT,
                tingkat TEXT NOT NULL DEFAULT 'info'
                    CHECK(tingkat IN ('info','warning','critical')),
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (anggaran_id) REFERENCES anggaran(id)
            );

            INSERT INTO jejak_rekam_new
                (id, anggaran_id, entitas, entitas_id, aksi, nilai_lama, nilai_baru, pesan, tingkat, created_at)
            SELECT jr.id, a.id, jr.entitas, jr.entitas_id, jr.aksi,
                jr.nilai_lama, jr.nilai_baru, jr.pesan, jr.tingkat, jr.created_at
            FROM jejak_rekam jr
            JOIN dokumen d ON d.id = jr.dokumen_id
            JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id;

            DROP TABLE jejak_rekam;
            ALTER TABLE jejak_rekam_new RENAME TO jejak_rekam;

            DROP TABLE IF EXISTS salinan_final;
            DROP TABLE IF EXISTS rencana_sementara;
            DROP TABLE IF EXISTS pagu_indikatif;
            DROP TABLE IF EXISTS dokumen_sub_kegiatan;
            DROP TABLE IF EXISTS dokumen;

            PRAGMA foreign_keys = ON;
        "#)?;

        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (10, 'Refactor arsitektur: anggaran, surat_edaran, penetapan')",
            [],
        )?;
    }

    // Migrasi 11: rekam (titik simpan penuh). Tabel & trigger dibuat oleh
    // schema::create_tables; di sini cukup tambah kolom rekam_id di penetapan.
    if versi_max < 11 {
        let sudah_ada: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('penetapan') WHERE name = 'rekam_id'",
            [],
            |row| row.get(0),
        )?;
        if sudah_ada == 0 {
            conn.execute_batch(
                "ALTER TABLE penetapan ADD COLUMN rekam_id INTEGER REFERENCES rekam(id);",
            )?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (11, 'Rekam: titik simpan penuh anggaran')",
            [],
        )?;
    }

    Ok(())
}


/// Versi skema terbaru. Naikkan setiap kali menambah blok migrasi baru
/// di `run_migrations`.
pub const VERSI_TERBARU: i64 = 11;

fn tabel_ada(conn: &Connection, nama: &str) -> Result<bool> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [nama],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n > 0)
}

/// DB baru dibuat langsung dengan skema terkini, jadi semua migrasi
/// dianggap sudah diterapkan.
fn tandai_db_baru(conn: &Connection) -> Result<()> {
    for versi in 5..=VERSI_TERBARU {
        conn.execute(
            "INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES (?1, 'Skema awal (instalasi baru)')",
            [versi],
        )?;
    }
    Ok(())
}

/// Salin file DB sebelum migrasi, mis. aerarium.db.bak-v9-1765720000
fn backup_sebelum_migrasi(db_path: &std::path::Path, versi_lama: i64) -> std::io::Result<PathBuf> {
    let detik = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut nama = db_path.file_name().unwrap_or_default().to_os_string();
    nama.push(format!(".bak-v{}-{}", versi_lama, detik));
    let tujuan = db_path.with_file_name(nama);
    std::fs::copy(db_path, &tujuan)?;
    Ok(tujuan)
}

/// Siapkan koneksi: tabel, penanda DB baru, backup, dan migrasi.
/// Dipisah dari `init_db` supaya bisa dites dengan DB sementara.
pub fn siapkan(conn: &Connection, db_path: Option<&std::path::Path>) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;

    // DB baru = tabel migrasi belum ada sama sekali
    let db_baru = !tabel_ada(conn, "migrasi")?;

    if !db_baru {
        let versi_lama: i64 = conn.query_row(
            "SELECT COALESCE(MAX(versi), 0) FROM migrasi",
            [],
            |row| row.get(0),
        )?;
        if versi_lama < VERSI_TERBARU {
            if let Some(path) = db_path {
                backup_sebelum_migrasi(path, versi_lama).map_err(|e| {
                    rusqlite::Error::ToSqlConversionFailure(
                        format!("Gagal membuat backup sebelum migrasi: {}", e).into(),
                    )
                })?;
            }
        }
    }

    schema::create_tables(conn)?;

    if db_baru {
        tandai_db_baru(conn)?;
    }

    run_migrations(conn)
}

pub fn init_db() -> Result<Connection> {
    let db_path = get_db_path();

    // Buat folder jika belum ada
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).ok();
    }

    let conn = Connection::open(&db_path)?;
    siapkan(&conn, Some(&db_path))?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn max_versi(conn: &Connection) -> i64 {
        conn.query_row("SELECT MAX(versi) FROM migrasi", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn db_baru_langsung_versi_terbaru() {
        let conn = Connection::open_in_memory().unwrap();
        siapkan(&conn, None).unwrap();
        assert_eq!(max_versi(&conn), VERSI_TERBARU);
        // Dipanggil ulang (seperti tiap command) tetap aman
        siapkan(&conn, None).unwrap();
        assert_eq!(max_versi(&conn), VERSI_TERBARU);
    }

    #[test]
    fn db_lama_tidak_dilompati_seed() {
        // DB lama: tabel migrasi ada, versi tertinggi 9
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE migrasi (id INTEGER PRIMARY KEY AUTOINCREMENT, versi INTEGER NOT NULL UNIQUE, deskripsi TEXT NOT NULL, diterapkan_at TEXT DEFAULT CURRENT_TIMESTAMP);
             INSERT INTO migrasi (versi, deskripsi) VALUES (9, 'lama');",
        )
        .unwrap();
        // Sebelum perbaikan, create_tables langsung menandai versi 10.
        schema::create_tables(&conn).unwrap();
        let versi: i64 = conn
            .query_row("SELECT MAX(versi) FROM migrasi", [], |r| r.get(0))
            .unwrap();
        assert_eq!(versi, 9, "create_tables tidak boleh menandai migrasi >= 5");
    }

    #[test]
    fn backup_dibuat_sebelum_migrasi() {
        let dir = std::env::temp_dir().join(format!("aerarium-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("aerarium.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE migrasi (id INTEGER PRIMARY KEY AUTOINCREMENT, versi INTEGER NOT NULL UNIQUE, deskripsi TEXT NOT NULL, diterapkan_at TEXT DEFAULT CURRENT_TIMESTAMP);
                 INSERT INTO migrasi (versi, deskripsi) VALUES (9, 'lama');",
            )
            .unwrap();
        }
        let p = backup_sebelum_migrasi(&path, 9).unwrap();
        assert!(p.exists());
        assert!(p.file_name().unwrap().to_string_lossy().starts_with("aerarium.db.bak-v9-"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
