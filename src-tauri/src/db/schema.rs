use rusqlite::{Connection, Result};

pub fn create_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(r#"
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS migrasi (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            versi INTEGER NOT NULL UNIQUE,
            deskripsi TEXT NOT NULL,
            diterapkan_at TEXT DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS tahun_anggaran (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun INTEGER NOT NULL UNIQUE,
            aktif INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );

        -- SATU anggaran per tahun per OPD
        -- tahap = perjalanan, bukan entitas berbeda
        CREATE TABLE IF NOT EXISTS anggaran (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL UNIQUE,
            tahap TEXT NOT NULL DEFAULT 'bebas'
                CHECK(tahap IN ('bebas','ppas','rka','perubahan')),
            catatan TEXT,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

        -- TAG: Surat Edaran sebagai referensi plafon (bukan pemicu versi)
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

        -- TAG: Penetapan resmi (DPA/DPPA) = snapshot permanen saat APBD ditetapkan
        CREATE TABLE IF NOT EXISTS penetapan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL CHECK(jenis IN ('DPA','DPPA')),
            nomor TEXT,
            tanggal TEXT,
            surat_edaran_id INTEGER,
            data_json TEXT NOT NULL,
            rekam_id INTEGER,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id),
            FOREIGN KEY (rekam_id) REFERENCES rekam(id)
        );

        -- REKAM: titik simpan anggaran, salinan penuh sampai level item.
        -- Tidak bisa diubah (lihat trigger di bawah).
        CREATE TABLE IF NOT EXISTS rekam (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL CHECK(jenis IN ('manual','otomatis','penetapan')),
            pesan TEXT NOT NULL,
            tahap TEXT NOT NULL,
            total_pagu REAL NOT NULL DEFAULT 0,
            total_rincian REAL NOT NULL DEFAULT 0,
            jumlah_sub_kegiatan INTEGER NOT NULL DEFAULT 0,
            jumlah_item INTEGER NOT NULL DEFAULT 0,
            data_json TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id)
        );
        CREATE INDEX IF NOT EXISTS idx_rekam_anggaran ON rekam(anggaran_id);

        CREATE TRIGGER IF NOT EXISTS rekam_tidak_bisa_diubah
        BEFORE UPDATE ON rekam
        BEGIN
            SELECT RAISE(ABORT, 'Rekam bersifat tetap dan tidak bisa diubah');
        END;

        CREATE TABLE IF NOT EXISTS shs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL DEFAULT 'SSH' CHECK(jenis IN ('SSH','SBU','HSPK','ASB')),
            sumber TEXT NOT NULL DEFAULT 'rencana' CHECK(sumber IN ('rencana','resmi')),
            kode TEXT NOT NULL,
            kode_kelompok TEXT,
            uraian_kelompok TEXT,
            id_sipd TEXT,
            uraian TEXT NOT NULL,
            spesifikasi TEXT,
            satuan TEXT NOT NULL,
            harga REAL NOT NULL DEFAULT 0,
            kode_rekening TEXT,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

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

        CREATE TABLE IF NOT EXISTS rekening (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kode TEXT NOT NULL UNIQUE,
            uraian TEXT NOT NULL,
            level INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sumber_dana (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            nama TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

        CREATE TABLE IF NOT EXISTS master_program (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );

        CREATE TABLE IF NOT EXISTS master_kegiatan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            master_program_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (master_program_id) REFERENCES master_program(id)
        );

        CREATE TABLE IF NOT EXISTS master_sub_kegiatan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            master_kegiatan_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (master_kegiatan_id) REFERENCES master_kegiatan(id)
        );

        -- Sub kegiatan dalam anggaran (bukan per dokumen)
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

        CREATE TABLE IF NOT EXISTS rincian_rekening (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_sub_kegiatan_id INTEGER NOT NULL,
            rekening_id INTEGER NOT NULL,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_sub_kegiatan_id) REFERENCES anggaran_sub_kegiatan(id),
            FOREIGN KEY (rekening_id) REFERENCES rekening(id)
        );

        CREATE TABLE IF NOT EXISTS rincian_pengelompokan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rincian_rekening_id INTEGER NOT NULL,
            label TEXT NOT NULL,
            jenis TEXT NOT NULL DEFAULT 'pengelompokan'
                CHECK(jenis IN ('pengelompokan','pemaketan')),
            sumber_dana_id INTEGER,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (rincian_rekening_id) REFERENCES rincian_rekening(id),
            FOREIGN KEY (sumber_dana_id) REFERENCES sumber_dana(id)
        );

        CREATE TABLE IF NOT EXISTS rincian_keterangan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rincian_pengelompokan_id INTEGER NOT NULL,
            label TEXT NOT NULL,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (rincian_pengelompokan_id) REFERENCES rincian_pengelompokan(id)
        );

        CREATE TABLE IF NOT EXISTS rincian_item (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rincian_keterangan_id INTEGER NOT NULL,
            shs_id INTEGER,
            uraian TEXT NOT NULL,
            spesifikasi TEXT,
            volume REAL NOT NULL DEFAULT 1,
            satuan TEXT NOT NULL,
            koef2 REAL,
            satuan2 TEXT,
            koef3 REAL,
            satuan3 TEXT,
            koef4 REAL,
            satuan4 TEXT,
            harga REAL NOT NULL DEFAULT 0,
            ppn REAL NOT NULL DEFAULT 0,
            realisasi REAL NOT NULL DEFAULT 0,
            dikunci INTEGER NOT NULL DEFAULT 0,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (rincian_keterangan_id) REFERENCES rincian_keterangan(id),
            FOREIGN KEY (shs_id) REFERENCES shs(id)
        );

        -- Audit trail: setiap perubahan rincian tercatat
        CREATE TABLE IF NOT EXISTS jejak_rekam (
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

        INSERT OR IGNORE INTO migrasi (versi, deskripsi) VALUES
            (1,  'Initial schema'),
            (2,  'Rename ssh to shs, tambah jenis SHS, tambah asal_keterangan dokumen'),
            (3,  'Tambah sumber_dana, rincian_rekening, rincian_pengelompokan, rincian_keterangan, rincian_item'),
            (4,  'Refactor ke master data');
        -- Versi 5 ke atas TIDAK di-seed di sini. Versi itu punya blok migrasi
        -- di db/mod.rs; seed di sini membuat migrasi dilewati pada DB lama.
        -- DB baru ditandai lewat db::tandai_db_baru().
    "#)?;

    Ok(())
}
