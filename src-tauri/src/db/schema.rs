use rusqlite::{Connection, Result};

/// Skema versi terbaru. Tidak mencatat versi migrasi: itu tugas `db::siapkan`,
/// supaya migrasi untuk database lama tidak terlewat.
pub fn create_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(TABEL_BIDANG)?;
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
            -- Uji coba yang sedang dimuat di ruang kerja; NULL = anggaran utama
            uji_coba_aktif_id INTEGER REFERENCES uji_coba(id),
            -- Isi anggaran utama selama uji coba dimuat; NULL di luar itu
            isi_utama_json TEXT,
            -- Perencana memilih menandai rincian dengan ancer-ancer pagu di tahap awal
            pakai_ancer_ancer INTEGER NOT NULL DEFAULT 0,
            -- Total ancer-ancer yang diberikan Bapeda; NULL = belum diisi
            total_ancer_ancer REAL,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

        -- Rekam (commit): isi lengkap anggaran sampai item pada satu saat
        CREATE TABLE IF NOT EXISTS rekam (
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
        CREATE INDEX IF NOT EXISTS idx_rekam_anggaran ON rekam(anggaran_id);

        -- Isi rekam tetap. induk_id dikecualikan: ia disambung ulang saat sebuah
        -- rekam bebas dihapus.
        CREATE TRIGGER IF NOT EXISTS rekam_tidak_bisa_diubah
        BEFORE UPDATE OF id, anggaran_id, uji_coba_id, jenis, pesan, tahap, data_json, total_pagu,
            total_rincian, jumlah_sub_kegiatan, jumlah_item, created_at ON rekam
        BEGIN
            SELECT RAISE(ABORT, 'Rekam bersifat tetap dan tidak bisa diubah');
        END;

        -- Uji coba (branch): skenario bebas, terpisah dari anggaran utama
        CREATE TABLE IF NOT EXISTS uji_coba (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            nama TEXT NOT NULL,
            rekam_dasar_id INTEGER,
            data_json TEXT NOT NULL,
            total_pagu REAL NOT NULL DEFAULT 0,
            total_rincian REAL NOT NULL DEFAULT 0,
            jumlah_sub_kegiatan INTEGER NOT NULL DEFAULT 0,
            jumlah_item INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            updated_at TEXT DEFAULT CURRENT_TIMESTAMP,
            -- Isi anggaran utama saat uji coba dibuat, diperbarui tiap kali diterapkan;
            -- NULL = tidak diketahui
            dasar_json TEXT,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (rekam_dasar_id) REFERENCES rekam(id) ON DELETE SET NULL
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

        -- TAG resmi: menandai satu rekam sebagai RKA, APBD, DPA, DPPA, atau pergeserannya
        -- beserta dasar hukumnya. nomor dan tanggal adalah identitas dokumennya: SE untuk
        -- RKA, Perda untuk APBD, dan pengesahan untuk lainnya.
        CREATE TABLE IF NOT EXISTS penetapan (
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
            -- Rekam yang diberi tag; NULL untuk penetapan sebelum migrasi 14
            rekam_id INTEGER REFERENCES rekam(id),
            -- Tiga kolom berikut hanya untuk pergeseran: tag yang digeser, nomor urutnya
            -- sejak DPA atau DPPA, dan persetujuan tiap pejabat
            dasar_id INTEGER REFERENCES penetapan(id),
            pergeseran_ke INTEGER,
            persetujuan_json TEXT,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (surat_edaran_id) REFERENCES surat_edaran(id)
        );

        -- Yang bisa diperbaiki hanya dasar hukumnya, bukan isi yang diberi tag
        CREATE TRIGGER IF NOT EXISTS penetapan_tidak_bisa_diubah
        BEFORE UPDATE OF id, anggaran_id, jenis, data_json, created_at, rekam_id, dasar_id, pergeseran_ke ON penetapan
        BEGIN
            SELECT RAISE(ABORT, 'Isi tag resmi tidak bisa diubah');
        END;
        CREATE TRIGGER IF NOT EXISTS penetapan_tidak_bisa_dihapus
        BEFORE DELETE ON penetapan
        BEGIN
            SELECT RAISE(ABORT, 'Tag resmi tidak bisa dihapus');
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
            -- usulan_shs_item.unik, untuk SHS rencana yang berasal dari usulan
            usulan_item TEXT,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

        CREATE INDEX IF NOT EXISTS idx_shs_tahun_sipd ON shs(tahun_anggaran_id, id_sipd);
        CREATE INDEX IF NOT EXISTS idx_shs_tahun_kode ON shs(tahun_anggaran_id, kode);
        CREATE INDEX IF NOT EXISTS idx_shs_tahun_harga ON shs(tahun_anggaran_id, harga);
        CREATE INDEX IF NOT EXISTS idx_shs_halaman ON shs(tahun_anggaran_id, sumber, jenis, kode);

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
            kinerja TEXT,
            indikator TEXT,
            satuan TEXT,
            FOREIGN KEY (master_kegiatan_id) REFERENCES master_kegiatan(id)
        );

        -- Nama yang berbeda dari tabel master sejak satu tahun, sampai ada catatan di tahun
        -- berikutnya. jenis adalah nama tabelnya. Tiap catatan memuat semua isiannya, dan ''
        -- berarti kosong. Dibaca dan ditulis lewat commands/nama_tahun.rs.
        CREATE TABLE IF NOT EXISTS nama_tahun (
            jenis TEXT NOT NULL CHECK (jenis IN ('master_program', 'master_kegiatan', 'master_sub_kegiatan', 'rekening')),
            master_id INTEGER NOT NULL,
            tahun INTEGER NOT NULL,
            uraian TEXT NOT NULL,
            kinerja TEXT NOT NULL DEFAULT '',
            indikator TEXT NOT NULL DEFAULT '',
            satuan TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (jenis, master_id, tahun)
        ) WITHOUT ROWID;
        CREATE TRIGGER IF NOT EXISTS hapus_nama_program AFTER DELETE ON master_program
            BEGIN DELETE FROM nama_tahun WHERE jenis = 'master_program' AND master_id = OLD.id; END;
        CREATE TRIGGER IF NOT EXISTS hapus_nama_kegiatan AFTER DELETE ON master_kegiatan
            BEGIN DELETE FROM nama_tahun WHERE jenis = 'master_kegiatan' AND master_id = OLD.id; END;
        CREATE TRIGGER IF NOT EXISTS hapus_nama_sub_kegiatan AFTER DELETE ON master_sub_kegiatan
            BEGIN DELETE FROM nama_tahun WHERE jenis = 'master_sub_kegiatan' AND master_id = OLD.id; END;
        CREATE TRIGGER IF NOT EXISTS hapus_nama_rekening AFTER DELETE ON rekening
            BEGIN DELETE FROM nama_tahun WHERE jenis = 'rekening' AND master_id = OLD.id; END;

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

        CREATE INDEX IF NOT EXISTS idx_rincian_item_shs ON rincian_item(shs_id);

        -- Ancer-ancer pagu dari Bapeda per uraian belanja, hanya untuk tahap sebelum RKA
        CREATE TABLE IF NOT EXISTS ancer_ancer (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            kelompok TEXT,
            uraian TEXT NOT NULL,
            pagu REAL NOT NULL DEFAULT 0,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id)
        );

        -- Item memakai ancer-ancer mana. item_id sengaja tanpa foreign key: item dihapus lalu
        -- dimuat lagi dengan id yang sama saat berpindah uji coba, dan penandanya harus bertahan.
        CREATE TABLE IF NOT EXISTS ancer_ancer_item (
            item_id INTEGER PRIMARY KEY,
            ancer_ancer_id INTEGER NOT NULL,
            FOREIGN KEY (ancer_ancer_id) REFERENCES ancer_ancer(id) ON DELETE CASCADE
        );

        -- Pilihan perencana, sub kegiatan mana yang terkena ancer-ancer. Tanpa baris berarti
        -- mengikuti bawaan: program penunjang. Memakai id master karena bertahan antar uji coba.
        CREATE TABLE IF NOT EXISTS ancer_ancer_sub (
            anggaran_id INTEGER NOT NULL,
            master_sub_kegiatan_id INTEGER NOT NULL,
            ikut INTEGER NOT NULL,
            PRIMARY KEY (anggaran_id, master_sub_kegiatan_id),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE,
            FOREIGN KEY (master_sub_kegiatan_id) REFERENCES master_sub_kegiatan(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_ancer_ancer_item ON ancer_ancer_item(ancer_ancer_id);

        -- Isi satu sub kegiatan menurut ekspor Excel SIPD. Terpisah dari rencana, bukan rekam
        -- dan bukan tag. Yang dipakai untuk mencocokkan adalah waktu_ekspor yang terbaru.
        CREATE TABLE IF NOT EXISTS unggahan_sipd (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            uraian TEXT NOT NULL,
            nama_berkas TEXT NOT NULL,
            waktu_ekspor TEXT NOT NULL,
            total REAL NOT NULL,
            isi_json TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_unggahan_sipd ON unggahan_sipd(anggaran_id);

        -- Item yang sudah diketik di SIPD. Kuncinya berisi letak dan nilai item, bukan id-nya,
        -- supaya tandanya gugur sendiri begitu rencananya berubah.
        CREATE TABLE IF NOT EXISTS centang_sipd (
            anggaran_id INTEGER NOT NULL,
            kunci TEXT NOT NULL,
            waktu TEXT NOT NULL,
            PRIMARY KEY (anggaran_id, kunci),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Perbedaan kecil yang dianggap sama. Kuncinya berisi kedua nilainya, supaya perbedaannya
        -- muncul lagi begitu salah satunya berubah.
        CREATE TABLE IF NOT EXISTS anggap_sama (
            anggaran_id INTEGER NOT NULL,
            kunci TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (anggaran_id, kunci),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Isian alat bantu gaji: jumlah per rekening, realisasinya, dan pengaturannya, tanpa data
        -- pegawai. Satu baris per anggaran dengan kode_sub_kegiatan kosong; yang berisi kode
        -- adalah isian lama yang tersimpan per sub kegiatan.
        CREATE TABLE IF NOT EXISTS hitungan_gaji (
            anggaran_id INTEGER NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            isi_json TEXT NOT NULL,
            PRIMARY KEY (anggaran_id, kode_sub_kegiatan),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Realisasi satu bulan menurut LPJ Administratif (SPJ Fungsional) SIPD, disalin apa adanya.
        -- sd_lalu dan pagu juga dari laporan itu, sehingga jumlah sampai bulan terakhir tetap
        -- benar walaupun laporan bulan sebelumnya belum diunggah.
        CREATE TABLE IF NOT EXISTS realisasi_rekening (
            anggaran_id INTEGER NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            kode_rekening TEXT NOT NULL,
            bulan INTEGER NOT NULL CHECK(bulan BETWEEN 1 AND 12),
            nominal REAL NOT NULL,
            sd_lalu REAL NOT NULL,
            pagu REAL NOT NULL,
            uraian_sub_kegiatan TEXT NOT NULL,
            uraian_rekening TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Kebutuhan setahun yang ditulis sendiri untuk menjaga kredit. Tanpa baris berarti
        -- memakai perkiraan otomatis.
        CREATE TABLE IF NOT EXISTS kebutuhan_rekening (
            anggaran_id INTEGER NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            kode_rekening TEXT NOT NULL,
            setahun REAL NOT NULL,
            PRIMARY KEY (anggaran_id, kode_sub_kegiatan, kode_rekening),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Realisasi fisik per item di satu bulan, dari lembar isian bidang. volume dan harga menurut
        -- satuan metodenya, dan target saat itu ikut disimpan. nilai NULL berarti volume x harga. item_id tanpa foreign key dan letaknya ikut disimpan, supaya realisasi
        -- tidak hilang bila itemnya dihapus dari anggaran.
        CREATE TABLE IF NOT EXISTS realisasi_volume (
            anggaran_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL,
            bulan INTEGER NOT NULL CHECK(bulan BETWEEN 1 AND 12),
            kode_sub_kegiatan TEXT NOT NULL,
            kode_rekening TEXT NOT NULL,
            uraian TEXT NOT NULL,
            satuan TEXT NOT NULL,
            volume REAL NOT NULL,
            nilai REAL,
            harga REAL NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            target REAL,
            bukti TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (anggaran_id, item_id, bulan),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Pilihan yang berlaku untuk seluruh aplikasi. Tanpa baris berarti bawaannya.
        CREATE TABLE IF NOT EXISTS pengaturan (
            kunci TEXT PRIMARY KEY,
            nilai TEXT NOT NULL
        );

        -- Cara menghitung realisasi fisik yang diganti dari bawaannya: A volume, B layanan per bulan,
        -- C persen selesai, E nilai yang diterima. target dan satuan diisi bila bukan menurut
        -- volume anggaran. selesai adalah bulan sejak item dinyatakan selesai di bawah pagu.
        CREATE TABLE IF NOT EXISTS cara_fisik (
            anggaran_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL,
            metode TEXT NOT NULL CHECK(metode IN ('A', 'B', 'C', 'E')),
            target REAL,
            satuan TEXT,
            selesai INTEGER,
            alasan TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (anggaran_id, item_id),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Usulan item SHS baru untuk diajukan, satu baris per berkas Excel
        CREATE TABLE IF NOT EXISTS usulan_shs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL,
            nomor TEXT NOT NULL DEFAULT '',
            judul TEXT NOT NULL DEFAULT '',
            nama TEXT NOT NULL DEFAULT '',
            jabatan TEXT NOT NULL DEFAULT '',
            opd TEXT NOT NULL DEFAULT '',
            singkatan TEXT NOT NULL DEFAULT '',
            diajukan INTEGER NOT NULL DEFAULT 0,
            justifikasi REAL NOT NULL DEFAULT 1.1,
            inflasi REAL NOT NULL DEFAULT 1.012,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );

        CREATE TABLE IF NOT EXISTS usulan_shs_item (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            usulan_id INTEGER NOT NULL,
            urutan INTEGER NOT NULL,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            spesifikasi TEXT NOT NULL,
            satuan TEXT NOT NULL,
            harga REAL,
            rekening TEXT NOT NULL,
            kelompok TEXT NOT NULL,
            -- Penanda tetap baris ini, karena semua baris ditulis ulang setiap disimpan
            unik TEXT NOT NULL DEFAULT '',
            rekening2 TEXT NOT NULL DEFAULT '',
            kertas_kerja TEXT NOT NULL DEFAULT '{}',
            -- Harga di SHS resmi saat diajukan (JSON). Harga lain yang muncul sesudahnya
            -- berarti usulannya terbit. NULL bila belum diajukan.
            harga_awal TEXT,
            -- SHS resmi yang dipasangkan sendiri, karena uraiannya berubah saat terbit
            resmi_id INTEGER,
            FOREIGN KEY (usulan_id) REFERENCES usulan_shs(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_usulan_shs_item ON usulan_shs_item(usulan_id);

        -- Rencana penarikan dana per bulan (anggaran kas). Memakai kode, bukan id, supaya tidak
        -- ikut berubah saat berpindah uji coba. Bulan tanpa baris berarti nol.
        CREATE TABLE IF NOT EXISTS anggaran_kas (
            anggaran_id INTEGER NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            kode_rekening TEXT NOT NULL,
            bulan INTEGER NOT NULL CHECK(bulan BETWEEN 1 AND 12),
            nominal REAL NOT NULL,
            PRIMARY KEY (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Volume tiap item per bulan, sumber nominal di anggaran_kas. item_id sengaja tanpa
        -- foreign key: item dihapus lalu dimuat lagi dengan id yang sama saat berpindah uji coba.
        CREATE TABLE IF NOT EXISTS anggaran_kas_item (
            anggaran_id INTEGER NOT NULL,
            item_id INTEGER NOT NULL,
            bulan INTEGER NOT NULL CHECK(bulan BETWEEN 1 AND 12),
            volume REAL NOT NULL,
            kode_sub_kegiatan TEXT NOT NULL,
            kode_rekening TEXT NOT NULL,
            PRIMARY KEY (anggaran_id, item_id, bulan),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Anggaran kas yang sudah disampaikan ke Kuasa BUD, untuk DPA, DPPA, atau pergeserannya
        CREATE TABLE IF NOT EXISTS anggaran_kas_catatan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            anggaran_id INTEGER NOT NULL,
            penetapan_id INTEGER NOT NULL,
            tanggal TEXT NOT NULL,
            data_json TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id),
            FOREIGN KEY (penetapan_id) REFERENCES penetapan(id)
        );
        CREATE TRIGGER IF NOT EXISTS anggaran_kas_catatan_tidak_bisa_diubah
        BEFORE UPDATE ON anggaran_kas_catatan
        BEGIN
            SELECT RAISE(ABORT, 'Catatan anggaran kas tidak bisa diubah');
        END;
        CREATE TRIGGER IF NOT EXISTS anggaran_kas_catatan_tidak_bisa_dihapus
        BEFORE DELETE ON anggaran_kas_catatan
        BEGIN
            SELECT RAISE(ABORT, 'Catatan anggaran kas tidak bisa dihapus');
        END;

        -- Prakiraan maju: persen kenaikan tahun berikutnya per jenis belanja
        CREATE TABLE IF NOT EXISTS prakiraan_maju (
            anggaran_id INTEGER PRIMARY KEY,
            pegawai REAL NOT NULL DEFAULT 0,
            barang_jasa REAL NOT NULL DEFAULT 0,
            modal REAL NOT NULL DEFAULT 0,
            lain REAL NOT NULL DEFAULT 0,
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE
        );

        -- Angka perencana yang mengganti hitungannya; 0 berarti tidak dianggarkan lagi. Memakai id
        -- master karena bertahan antar uji coba.
        CREATE TABLE IF NOT EXISTS prakiraan_maju_sub (
            anggaran_id INTEGER NOT NULL,
            master_sub_kegiatan_id INTEGER NOT NULL,
            nilai REAL NOT NULL,
            PRIMARY KEY (anggaran_id, master_sub_kegiatan_id),
            FOREIGN KEY (anggaran_id) REFERENCES anggaran(id) ON DELETE CASCADE,
            FOREIGN KEY (master_sub_kegiatan_id) REFERENCES master_sub_kegiatan(id) ON DELETE CASCADE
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

        -- Salinan utuh dokumen dari model lama (v0.4.x), dibuat oleh migrasi 10.
        -- Bukan penetapan resmi; hanya supaya tidak ada data lama yang hilang.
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

    Ok(())
}

/// Tag bidang beserta sub kegiatannya. bidang_id NULL berarti sengaja dikosongkan, dan tanpa
/// baris berarti mengikuti bawaan: program penunjang dipegang bidang yang bertanda penunjang.
pub const TABEL_BIDANG: &str = "
    CREATE TABLE IF NOT EXISTS bidang (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        nama TEXT NOT NULL UNIQUE COLLATE NOCASE,
        penunjang INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE IF NOT EXISTS sub_kegiatan_bidang (
        kode_sub_kegiatan TEXT PRIMARY KEY,
        bidang_id INTEGER REFERENCES bidang(id) ON DELETE SET NULL
    );";

/// Hanya sekali, supaya tag yang dihapus tidak muncul lagi.
pub const BIDANG_AWAL: &str = "INSERT OR IGNORE INTO bidang (nama, penunjang) VALUES ('Sekretariat', 1);";
