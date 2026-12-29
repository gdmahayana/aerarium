use rusqlite::{types::ValueRef, Connection, Result};
use serde_json::{json, Map, Value};

/// Satu langkah migrasi. Dijalankan di dalam transaksi dengan foreign key mati.
pub struct Migrasi {
    pub versi: i64,
    pub deskripsi: &'static str,
    pub jalankan: fn(&Connection) -> Result<()>,
}

/// Semua migrasi, urut naik. Versi 1-4 adalah skema awal yang tidak punya langkah.
pub const DAFTAR: &[Migrasi] = &[
    Migrasi { versi: 5, deskripsi: "Tambah pagu_indikatif dan pagu_indikatif_id di rincian_item", jalankan: v5 },
    Migrasi { versi: 6, deskripsi: "Tambah Perubahan DPA-SKPD dan Perubahan DPPA-SKPD ke jenis dokumen", jalankan: v6 },
    Migrasi { versi: 7, deskripsi: "Hapus jenis Perubahan DPA-SKPD dan Perubahan DPPA-SKPD", jalankan: v7 },
    Migrasi { versi: 8, deskripsi: "Tambah tabel kode_barang dan shs_rekening", jalankan: v8 },
    Migrasi { versi: 9, deskripsi: "Rekening populate via import SHS", jalankan: |_| Ok(()) },
    Migrasi { versi: 10, deskripsi: "Refactor arsitektur: anggaran, surat_edaran, penetapan", jalankan: v10 },
    Migrasi { versi: 11, deskripsi: "Lepas pagu_indikatif_id dari rincian_item", jalankan: v11 },
    Migrasi { versi: 12, deskripsi: "Tambah rekam dan uji_coba", jalankan: v12 },
    Migrasi { versi: 13, deskripsi: "Tambah kinerja, indikator, satuan di master_sub_kegiatan", jalankan: v13 },
    Migrasi { versi: 14, deskripsi: "Satukan rekam: jenis, tahap, dan rekam_id di penetapan", jalankan: v14 },
    Migrasi { versi: 15, deskripsi: "Cocokkan item rincian dengan SHS yang sudah ada", jalankan: v15 },
    Migrasi { versi: 16, deskripsi: "Hapus harga yang tercatat sebagai rekening", jalankan: v16 },
    Migrasi { versi: 17, deskripsi: "Tag resmi: jenis RKA dan APBD, serta dasar hukum di penetapan", jalankan: v17 },
    Migrasi { versi: 18, deskripsi: "Simpan isi awal uji coba untuk Terapkan per item", jalankan: v18 },
    Migrasi { versi: 19, deskripsi: "Tag pergeseran DPA dan DPPA beserta persetujuannya", jalankan: v19 },
    Migrasi { versi: 20, deskripsi: "Ancer-ancer pagu untuk tahap awal", jalankan: v20 },
    Migrasi { versi: 21, deskripsi: "Total ancer-ancer dari Bapeda dan nominal semula tiap baris", jalankan: v21 },
    Migrasi { versi: 22, deskripsi: "Angka Bapeda kembali seperti semula, dan pilihan sub kegiatan yang terkena", jalankan: v22 },
    Migrasi { versi: 23, deskripsi: "Ekspor SIPD yang diunggah untuk dicocokkan", jalankan: |_| Ok(()) },
    Migrasi { versi: 24, deskripsi: "Tanda item yang sudah diketik di SIPD", jalankan: |_| Ok(()) },
    Migrasi { versi: 25, deskripsi: "Isian hitungan gaji per sub kegiatan", jalankan: |_| Ok(()) },
    Migrasi { versi: 26, deskripsi: "Usulan SHS", jalankan: |_| Ok(()) },
    Migrasi { versi: 27, deskripsi: "Anggaran kas per bulan dan catatannya", jalankan: |_| Ok(()) },
    Migrasi { versi: 28, deskripsi: "Prakiraan maju", jalankan: |_| Ok(()) },
    Migrasi { versi: 29, deskripsi: "Realisasi per rekening dari LPJ SIPD", jalankan: |_| Ok(()) },
    Migrasi { versi: 30, deskripsi: "Realisasi volume per item dari lembar bidang", jalankan: |_| Ok(()) },
    Migrasi { versi: 31, deskripsi: "Volume anggaran kas per item", jalankan: |_| Ok(()) },
    Migrasi { versi: 32, deskripsi: "Bidang menjadi tag, dan metode realisasi fisik per item", jalankan: v32 },
    Migrasi { versi: 33, deskripsi: "Pengaturan aplikasi", jalankan: |_| Ok(()) },
    Migrasi { versi: 34, deskripsi: "Kertas kerja usulan SHS, dan SHS rencana dari usulan", jalankan: v34 },
    Migrasi { versi: 35, deskripsi: "Usulan SHS yang terbit dikenali dari impor SHS resmi", jalankan: v35 },
    Migrasi { versi: 36, deskripsi: "Perbedaan kecil yang dianggap sama", jalankan: |_| Ok(()) },
    Migrasi { versi: 37, deskripsi: "Nama dan indikator per tahun", jalankan: |_| Ok(()) },
    Migrasi { versi: 38, deskripsi: "jejak_rekam yang masih memakai dokumen_id", jalankan: v38 },
];

pub const VERSI_TERBARU: i64 = 38;

pub fn kolom_ada(conn: &Connection, tabel: &str, kolom: &str) -> Result<bool> {
    conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        [tabel, kolom],
        |row| Ok(row.get::<_, i64>(0)? > 0),
    )
}

fn v5(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS pagu_indikatif (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            dokumen_id INTEGER NOT NULL,
            kode_rekening TEXT,
            uraian TEXT NOT NULL,
            pagu REAL NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (dokumen_id) REFERENCES dokumen(id) ON DELETE CASCADE
        );",
    )?;
    if !kolom_ada(conn, "rincian_item", "pagu_indikatif_id")? {
        conn.execute_batch(
            "ALTER TABLE rincian_item ADD COLUMN pagu_indikatif_id INTEGER REFERENCES pagu_indikatif(id) ON DELETE SET NULL;",
        )?;
    }
    Ok(())
}

fn v6(conn: &Connection) -> Result<()> {
    conn.execute_batch(r#"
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
    "#)
}

fn v7(conn: &Connection) -> Result<()> {
    conn.execute_batch(r#"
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
    "#)
}

fn v8(conn: &Connection) -> Result<()> {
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
    "#)
}

/// `anggaran` menggantikan `dokumen`. Isi dokumen terakhir tiap tahun menjadi
/// anggaran berjalan; semua dokumen disalin utuh ke `arsip_dokumen`.
fn v10(conn: &Connection) -> Result<()> {
    // Kolom ini belum ada di database dari v0.2.x
    if !kolom_ada(conn, "dokumen_sub_kegiatan", "bebas_shs")? {
        conn.execute_batch("ALTER TABLE dokumen_sub_kegiatan ADD COLUMN bebas_shs INTEGER NOT NULL DEFAULT 0;")?;
    }
    conn.execute_batch(r#"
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

    CREATE TABLE IF NOT EXISTS arsip_dokumen (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        anggaran_id INTEGER NOT NULL,
        dokumen_id_lama INTEGER NOT NULL,
        jenis TEXT NOT NULL,
        versi INTEGER NOT NULL,
        status TEXT NOT NULL,
        data_json TEXT NOT NULL,
        created_at TEXT DEFAULT CURRENT_TIMESTAMP,
        FOREIGN KEY (anggaran_id) REFERENCES anggaran(id)
    );
    "#)?;

    arsipkan_dokumen(conn)?;

    conn.execute_batch(r#"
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
        CASE WHEN d.jenis IN ('RKA-SKPD Perubahan','DPPA-SKPD') THEN 'perubahan' ELSE 'normal' END,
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
    SELECT a.id, dsk.master_sub_kegiatan_id, SUM(dsk.pagu), dsk.sumber_dana_id,
        dsk.lokasi, dsk.waktu_pelaksanaan, dsk.keluaran, dsk.target_keluaran,
        dsk.bebas_shs, MIN(dsk.created_at)
    FROM dokumen_sub_kegiatan dsk
    JOIN dokumen d ON d.id = dsk.dokumen_id
    JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
    WHERE d.id = (
        SELECT MAX(d2.id) FROM dokumen d2
        WHERE d2.tahun_anggaran_id = d.tahun_anggaran_id
    )
    -- Skema lama membolehkan sub kegiatan yang sama dua kali; pagunya dijumlahkan
    GROUP BY a.id, dsk.master_sub_kegiatan_id;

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
    SELECT rr.id, ask.id, rr.rekening_id, rr.urutan, rr.created_at
    FROM rincian_rekening rr
    JOIN dokumen_sub_kegiatan dsk ON dsk.id = rr.dokumen_sub_kegiatan_id
    JOIN dokumen d ON d.id = dsk.dokumen_id
    JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
    JOIN anggaran_sub_kegiatan ask ON ask.anggaran_id = a.id
        AND ask.master_sub_kegiatan_id = dsk.master_sub_kegiatan_id
    WHERE d.id = (
        SELECT MAX(d2.id) FROM dokumen d2
        WHERE d2.tahun_anggaran_id = d.tahun_anggaran_id
    );

    UPDATE rincian_item SET pagu_indikatif_id = NULL;

    -- Rincian dokumen yang lebih lama sudah tersalin di arsip_dokumen
    DELETE FROM rincian_pengelompokan
        WHERE rincian_rekening_id NOT IN (SELECT id FROM rincian_rekening_new);
    DELETE FROM rincian_keterangan
        WHERE rincian_pengelompokan_id NOT IN (SELECT id FROM rincian_pengelompokan);
    DELETE FROM rincian_item
        WHERE rincian_keterangan_id NOT IN (SELECT id FROM rincian_keterangan);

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
    "#)
}

/// `rincian_item.pagu_indikatif_id` menunjuk tabel yang dihapus migrasi 10. Selama
/// kolom itu ada, SQLite menolak setiap tambah/hapus item ("no such table").
fn v11(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "rincian_item", "pagu_indikatif_id")? {
        return Ok(());
    }
    const KOLOM: &str = "id, rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan,
        koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, realisasi, dikunci, urutan, created_at";
    conn.execute_batch(&format!(r#"
        CREATE TABLE rincian_item_new (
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
        INSERT INTO rincian_item_new ({KOLOM}) SELECT {KOLOM} FROM rincian_item;
        DROP TABLE rincian_item;
        ALTER TABLE rincian_item_new RENAME TO rincian_item;
    "#))
}

/// Tabel `rekam` dan `uji_coba` sendiri dibuat oleh `schema::create_tables`.
fn v12(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "anggaran", "uji_coba_aktif_id")? {
        conn.execute_batch(
            "ALTER TABLE anggaran ADD COLUMN uji_coba_aktif_id INTEGER REFERENCES uji_coba(id);
             ALTER TABLE anggaran ADD COLUMN isi_utama_json TEXT;",
        )?;
    }
    Ok(())
}

fn v13(conn: &Connection) -> Result<()> {
    for kolom in ["kinerja", "indikator", "satuan"] {
        if !kolom_ada(conn, "master_sub_kegiatan", kolom)? {
            conn.execute_batch(&format!("ALTER TABLE master_sub_kegiatan ADD COLUMN {kolom} TEXT;"))?;
        }
    }
    Ok(())
}

/// Dua bentuk `rekam` pernah beredar: yang punya cabang (migrasi 12) dan yang punya
/// jenis serta tahap (build lokal). Keduanya disalin ke satu bentuk, dan data_json
/// tidak disentuh.
fn v14(conn: &Connection) -> Result<()> {
    if kolom_ada(conn, "penetapan", "id")? && !kolom_ada(conn, "penetapan", "rekam_id")? {
        conn.execute_batch("ALTER TABLE penetapan ADD COLUMN rekam_id INTEGER REFERENCES rekam(id);")?;
    }
    let bercabang = kolom_ada(conn, "rekam", "uji_coba_id")?;
    let berjenis = kolom_ada(conn, "rekam", "jenis")?;
    let asal = match (bercabang, berjenis) {
        (true, false) => "uji_coba_id, induk_id, CASE WHEN otomatis THEN 'otomatis' ELSE 'manual' END, NULL",
        // Tanpa cabang, setiap rekam melanjutkan rekam sebelumnya di anggaran yang sama
        (false, true) => "NULL, LAG(id) OVER (PARTITION BY anggaran_id ORDER BY id), jenis, tahap",
        // Belum ada, atau sudah berbentuk akhir
        _ => return Ok(()),
    };
    conn.execute_batch(&format!(r#"
        CREATE TABLE rekam_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            uji_coba_id INTEGER,
            induk_id INTEGER,
            jenis TEXT NOT NULL CHECK(jenis IN ('manual','otomatis','penetapan')),
            pesan TEXT,
            tahap TEXT,
            data_json TEXT NOT NULL,
            total_pagu REAL NOT NULL DEFAULT 0,
            total_rincian REAL NOT NULL DEFAULT 0,
            jumlah_sub_kegiatan INTEGER NOT NULL DEFAULT 0,
            jumlah_item INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (uji_coba_id) REFERENCES uji_coba(id),
            FOREIGN KEY (induk_id) REFERENCES rekam(id) ON DELETE SET NULL
        );
        INSERT INTO rekam_new (id, anggaran_id, uji_coba_id, induk_id, jenis, tahap, pesan, data_json,
            total_pagu, total_rincian, jumlah_sub_kegiatan, jumlah_item, created_at)
        SELECT id, anggaran_id, {asal}, pesan, data_json,
            total_pagu, total_rincian, jumlah_sub_kegiatan, jumlah_item, created_at
        FROM rekam ORDER BY id;
        DROP TABLE rekam;
        ALTER TABLE rekam_new RENAME TO rekam;
    "#))
}

/// Sebelumnya hanya impor rincian yang mencocokkan SHS, sehingga SHS yang diimpor
/// belakangan tidak pernah terhubung.
fn v15(conn: &Connection) -> Result<()> {
    let anggaran: Vec<i64> =
        conn.prepare("SELECT id FROM anggaran")?.query_map([], |r| r.get(0))?.collect::<Result<_>>()?;
    for id in anggaran {
        crate::commands::tautan_shs::cocokkan(conn, id)?;
    }
    Ok(())
}

/// Versi lama menamai semua akun "Belanja", termasuk harga dari impor SHS yang bergeser,
/// sehingga pembersihan saat impor ulang melewatkannya.
fn v16(conn: &Connection) -> Result<()> {
    crate::commands::rekening::bersihkan_bukan_kode(conn)
}

/// CHECK pada `jenis` tidak bisa diubah di tempat, jadi tabelnya disalin. Penetapan
/// lama dipertahankan apa adanya; dasar hukumnya dilengkapi pengguna.
fn v17(conn: &Connection) -> Result<()> {
    if kolom_ada(conn, "penetapan", "perda_nomor")? {
        return Ok(());
    }
    const KOLOM: &str =
        "id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, data_json, created_at, rekam_id";
    conn.execute_batch(&format!(r#"
        CREATE TABLE penetapan_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL CHECK(jenis IN ('RKA','APBD','DPA','DPPA')),
            nomor TEXT,
            tanggal TEXT,
            surat_edaran_id INTEGER,
            data_json TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            perda_nomor TEXT,
            perda_tanggal TEXT,
            perkada_nomor TEXT,
            perkada_tanggal TEXT,
            rekam_id INTEGER REFERENCES rekam(id),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id)
        );
        INSERT INTO penetapan_new ({KOLOM}) SELECT {KOLOM} FROM penetapan;
        DROP TABLE penetapan;
        ALTER TABLE penetapan_new RENAME TO penetapan;
    "#))
}

/// Isi awal uji coba yang sudah ada diambil dari rekam dasarnya. Isi uji coba dan
/// rekamnya sendiri tidak disentuh.
fn v18(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "uji_coba", "id")? || kolom_ada(conn, "uji_coba", "dasar_json")? {
        return Ok(());
    }
    conn.execute_batch(
        "ALTER TABLE uji_coba ADD COLUMN dasar_json TEXT;
         UPDATE uji_coba SET dasar_json =
            (SELECT r.data_json FROM rekam r WHERE r.id = rekam_dasar_id AND r.uji_coba_id IS NULL);",
    )?;
    // Uji coba yang dibuat dari dalam uji coba lain bermula dari tempat yang sama dengan induknya
    while conn.execute(
        "UPDATE uji_coba SET dasar_json = (SELECT i.dasar_json FROM rekam r JOIN uji_coba i ON i.id = r.uji_coba_id
                                           WHERE r.id = uji_coba.rekam_dasar_id)
         WHERE dasar_json IS NULL AND EXISTS (SELECT 1 FROM rekam r JOIN uji_coba i ON i.id = r.uji_coba_id
                                              WHERE r.id = uji_coba.rekam_dasar_id AND i.dasar_json IS NOT NULL)",
        [],
    )? > 0 {}
    Ok(())
}

/// Seperti v17: CHECK pada `jenis` hanya bisa diubah dengan menyalin tabelnya. Tag yang
/// sudah ada disalin apa adanya, dan trigger pengunci dibuat lagi oleh `create_tables`.
fn v19(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "penetapan", "id")? || kolom_ada(conn, "penetapan", "dasar_id")? {
        return Ok(());
    }
    const KOLOM: &str = "id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, data_json, created_at,
        perda_nomor, perda_tanggal, perkada_nomor, perkada_tanggal, rekam_id";
    conn.execute_batch(&format!(r#"
        CREATE TABLE penetapan_new (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            jenis TEXT NOT NULL CHECK(jenis IN ('RKA','APBD','DPA','DPPA','PERGESERAN_DPA','PERGESERAN_DPPA')),
            nomor TEXT,
            tanggal TEXT,
            surat_edaran_id INTEGER,
            data_json TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            perda_nomor TEXT,
            perda_tanggal TEXT,
            perkada_nomor TEXT,
            perkada_tanggal TEXT,
            rekam_id INTEGER REFERENCES rekam(id),
            dasar_id INTEGER REFERENCES penetapan(id),
            pergeseran_ke INTEGER,
            persetujuan_json TEXT,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id)
        );
        INSERT INTO penetapan_new ({KOLOM}) SELECT {KOLOM} FROM penetapan;
        DROP TABLE penetapan;
        ALTER TABLE penetapan_new RENAME TO penetapan;
    "#))
}

/// Tabel ancer-ancer sendiri dibuat oleh `create_tables`.
fn v20(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "anggaran", "id")? || kolom_ada(conn, "anggaran", "pakai_ancer_ancer")? {
        return Ok(());
    }
    conn.execute_batch("ALTER TABLE anggaran ADD COLUMN pakai_ancer_ancer INTEGER NOT NULL DEFAULT 0;")
}

fn v21(conn: &Connection) -> Result<()> {
    if kolom_ada(conn, "anggaran", "id")? && !kolom_ada(conn, "anggaran", "total_ancer_ancer")? {
        conn.execute_batch("ALTER TABLE anggaran ADD COLUMN total_ancer_ancer REAL;")?;
    }
    if kolom_ada(conn, "ancer_ancer", "id")? && !kolom_ada(conn, "ancer_ancer", "pagu_awal")? {
        conn.execute_batch(
            "ALTER TABLE ancer_ancer ADD COLUMN pagu_awal REAL NOT NULL DEFAULT 0;
             UPDATE ancer_ancer SET pagu_awal = pagu;",
        )?;
    }
    Ok(())
}

/// Pergeseran kini dibaca dari rincian, jadi geseran manual dikembalikan. Geseran tidak mengubah
/// jumlah; daftar yang jumlahnya berbeda pernah dibetulkan lewat Ubah, jadi dibiarkan.
fn v22(conn: &Connection) -> Result<()> {
    if kolom_ada(conn, "ancer_ancer", "pagu_awal")? {
        conn.execute_batch(
            "UPDATE ancer_ancer SET pagu = pagu_awal WHERE anggaran_id IN (
                SELECT anggaran_id FROM ancer_ancer GROUP BY anggaran_id HAVING ABS(SUM(pagu) - SUM(pagu_awal)) < 0.5);
             ALTER TABLE ancer_ancer DROP COLUMN pagu_awal;",
        )?;
    }
    Ok(())
}

fn v32(conn: &Connection) -> Result<()> {
    conn.execute_batch(super::schema::TABEL_BIDANG)?;
    conn.execute_batch(super::schema::BIDANG_AWAL)?;
    if kolom_ada(conn, "bidang_sub_kegiatan", "bidang")? {
        // Tag berlaku untuk semua tahun; kalau berbeda, yang dipakai dari anggaran terbaru
        conn.execute_batch(
            "INSERT OR IGNORE INTO bidang (nama) SELECT bidang FROM bidang_sub_kegiatan ORDER BY anggaran_id;
             INSERT OR REPLACE INTO sub_kegiatan_bidang (kode_sub_kegiatan, bidang_id)
                SELECT l.kode_sub_kegiatan, b.id FROM bidang_sub_kegiatan l JOIN bidang b ON b.nama = l.bidang ORDER BY l.anggaran_id;
             DROP TABLE bidang_sub_kegiatan;",
        )?;
    }
    if kolom_ada(conn, "realisasi_volume", "volume")? && !kolom_ada(conn, "realisasi_volume", "bukti")? {
        conn.execute_batch(
            "ALTER TABLE realisasi_volume ADD COLUMN target REAL;
             ALTER TABLE realisasi_volume ADD COLUMN bukti TEXT NOT NULL DEFAULT '';",
        )?;
    }
    Ok(())
}

fn v34(conn: &Connection) -> Result<()> {
    for (tabel, kolom, bentuk) in [
        ("shs", "usulan_item", "TEXT"),
        ("usulan_shs", "justifikasi", "REAL NOT NULL DEFAULT 1.1"),
        ("usulan_shs", "inflasi", "REAL NOT NULL DEFAULT 1.012"),
        ("usulan_shs_item", "unik", "TEXT NOT NULL DEFAULT ''"),
        ("usulan_shs_item", "rekening2", "TEXT NOT NULL DEFAULT ''"),
        ("usulan_shs_item", "kertas_kerja", "TEXT NOT NULL DEFAULT '{}'"),
    ] {
        // Tabel yang belum ada dibuat utuh oleh `create_tables`
        if kolom_ada(conn, tabel, "id")? && !kolom_ada(conn, tabel, kolom)? {
            conn.execute_batch(&format!("ALTER TABLE {tabel} ADD COLUMN {kolom} {bentuk};"))?;
        }
    }
    if kolom_ada(conn, "usulan_shs_item", "unik")? {
        conn.execute_batch("UPDATE usulan_shs_item SET unik = 'lama-' || id WHERE unik = '';")?;
    }
    Ok(())
}

fn v35(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "usulan_shs_item", "id")? {
        return Ok(());
    }
    if !kolom_ada(conn, "usulan_shs_item", "resmi_id")? {
        conn.execute_batch(
            "ALTER TABLE usulan_shs_item ADD COLUMN harga_awal TEXT;
             ALTER TABLE usulan_shs_item ADD COLUMN resmi_id INTEGER;",
        )?;
    }
    crate::commands::usulan_shs::catat_harga_awal(conn)
}

/// Build refactor awal mencatat migrasi 10 tanpa menjalankannya. Bila `rincian_rekening`
/// lalu diperbaiki dengan tangan, `versi_skema` menganggapnya sudah jalan dan jejak_rekam
/// tertinggal dalam bentuk lama, sehingga tag tidak bisa diberikan.
fn v38(conn: &Connection) -> Result<()> {
    if !kolom_ada(conn, "jejak_rekam", "dokumen_id")? || kolom_ada(conn, "jejak_rekam", "anggaran_id")? {
        return Ok(());
    }
    const KOLOM: &str = "entitas, entitas_id, aksi, nilai_lama, nilai_baru, pesan, tingkat, created_at";
    conn.execute_batch(
        "CREATE TABLE jejak_rekam_v38 (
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
        );",
    )?;
    // Tanpa tabel dokumen, catatan lama tidak bisa dihubungkan ke anggaran. Isinya tetap ada
    // di cadangan yang dibuat sebelum migrasi.
    if kolom_ada(conn, "dokumen", "tahun_anggaran_id")? {
        conn.execute_batch(&format!(
            "INSERT INTO jejak_rekam_v38 (id, anggaran_id, {KOLOM})
             SELECT jr.id, a.id, {KOLOM_JR} FROM jejak_rekam jr
             JOIN dokumen d ON d.id = jr.dokumen_id
             JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id;",
            KOLOM_JR = KOLOM.split(", ").map(|k| format!("jr.{k}")).collect::<Vec<_>>().join(", "),
        ))?;
    }
    conn.execute_batch(
        "DROP TABLE jejak_rekam;
         ALTER TABLE jejak_rekam_v38 RENAME TO jejak_rekam;",
    )
}

fn arsipkan_dokumen(conn: &Connection) -> Result<()> {
    const SUB: &str = "SELECT id FROM dokumen_sub_kegiatan WHERE dokumen_id = ?1";
    let rek = format!("SELECT id FROM rincian_rekening WHERE dokumen_sub_kegiatan_id IN ({SUB})");
    let pg = format!("SELECT id FROM rincian_pengelompokan WHERE rincian_rekening_id IN ({rek})");
    let ket = format!("SELECT id FROM rincian_keterangan WHERE rincian_pengelompokan_id IN ({pg})");
    let bagian = [
        ("dokumen", "SELECT * FROM dokumen WHERE id = ?1".to_string()),
        ("salinan_final", "SELECT * FROM salinan_final WHERE dokumen_id = ?1".to_string()),
        ("rencana_sementara", "SELECT * FROM rencana_sementara WHERE dokumen_id = ?1".to_string()),
        ("pagu_indikatif", "SELECT * FROM pagu_indikatif WHERE dokumen_id = ?1".to_string()),
        ("sub_kegiatan", "SELECT dsk.*, m.kode, m.uraian FROM dokumen_sub_kegiatan dsk
            LEFT JOIN master_sub_kegiatan m ON m.id = dsk.master_sub_kegiatan_id WHERE dsk.dokumen_id = ?1".to_string()),
        ("rincian_rekening", format!("SELECT rr.*, r.kode, r.uraian FROM rincian_rekening rr
            LEFT JOIN rekening r ON r.id = rr.rekening_id WHERE rr.id IN ({rek})")),
        ("rincian_pengelompokan", format!("SELECT * FROM rincian_pengelompokan WHERE id IN ({pg})")),
        ("rincian_keterangan", format!("SELECT * FROM rincian_keterangan WHERE id IN ({ket})")),
        ("rincian_item", format!("SELECT * FROM rincian_item WHERE rincian_keterangan_id IN ({ket})")),
    ];

    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM dokumen ORDER BY id")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_>>()?;
    for id in ids {
        let mut data = Map::new();
        for (nama, sql) in &bagian {
            data.insert(nama.to_string(), baris_json(conn, sql, id)?);
        }
        conn.execute(
            "INSERT INTO arsip_dokumen (anggaran_id, dokumen_id_lama, jenis, versi, status, data_json, created_at)
             SELECT a.id, d.id, d.jenis, d.versi, d.status, ?2, d.created_at
             FROM dokumen d JOIN anggaran a ON a.tahun_anggaran_id = d.tahun_anggaran_id
             WHERE d.id = ?1",
            rusqlite::params![id, Value::Object(data).to_string()],
        )?;
    }
    Ok(())
}

/// Semua baris hasil query sebagai array objek JSON, apa pun kolomnya.
fn baris_json(conn: &Connection, sql: &str, id: i64) -> Result<Value> {
    let mut stmt = conn.prepare(sql)?;
    let kolom: Vec<String> = stmt.column_names().iter().map(|k| k.to_string()).collect();
    let baris = stmt
        .query_map([id], |row| {
            let mut objek = Map::new();
            for (i, nama) in kolom.iter().enumerate() {
                let nilai = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(t) | ValueRef::Blob(t) => json!(String::from_utf8_lossy(t)),
                };
                objek.insert(nama.clone(), nilai);
            }
            Ok(Value::Object(objek))
        })?
        .collect::<Result<Vec<_>>>()?;
    Ok(Value::Array(baris))
}
