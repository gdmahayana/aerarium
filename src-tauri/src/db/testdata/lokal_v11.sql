PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE migrasi (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            versi INTEGER NOT NULL UNIQUE,
            deskripsi TEXT NOT NULL,
            diterapkan_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
INSERT INTO migrasi VALUES(1,1,'Initial schema','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(2,2,'Rename ssh to shs, tambah jenis SHS, tambah asal_keterangan dokumen','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(3,3,'Tambah sumber_dana, rincian_rekening, rincian_pengelompokan, rincian_keterangan, rincian_item','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(4,4,'Refactor ke master data: master_program, master_kegiatan, master_sub_kegiatan, dokumen_sub_kegiatan','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(5,5,'Tambah pagu_indikatif dan pagu_indikatif_id di rincian_item','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(6,6,'6','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(7,7,'7','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(8,8,'8','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(9,9,'9','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(14,10,'Refactor arsitektur: anggaran, surat_edaran, penetapan','2026-12-22 07:01:11');
INSERT INTO migrasi VALUES(15,11,'Rekam: titik simpan penuh anggaran','2026-12-22 07:01:11');
CREATE TABLE tahun_anggaran (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun INTEGER NOT NULL UNIQUE,
            aktif INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
INSERT INTO tahun_anggaran VALUES(1,2027,1,'2026-12-22 07:01:11');
CREATE TABLE shs (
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
CREATE TABLE rekening (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kode TEXT NOT NULL UNIQUE,
            uraian TEXT NOT NULL,
            level INTEGER NOT NULL
        );
INSERT INTO rekening VALUES(1,'5.1.02','Belanja',3);
CREATE TABLE sumber_dana (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            nama TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );
CREATE TABLE master_program (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
INSERT INTO master_program VALUES(1,'P','Program',1,'2026-12-22 07:01:11');
CREATE TABLE master_kegiatan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            master_program_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (master_program_id) REFERENCES master_program(id)
        );
INSERT INTO master_kegiatan VALUES(1,1,'K','Kegiatan',1,'2026-12-22 07:01:11');
CREATE TABLE master_sub_kegiatan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            master_kegiatan_id INTEGER NOT NULL,
            kode TEXT NOT NULL,
            uraian TEXT NOT NULL,
            aktif INTEGER NOT NULL DEFAULT 1,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (master_kegiatan_id) REFERENCES master_kegiatan(id)
        );
INSERT INTO master_sub_kegiatan VALUES(1,1,'A','Sub A',1,'2026-12-22 07:01:11');
INSERT INTO master_sub_kegiatan VALUES(2,1,'B','Sub B',1,'2026-12-22 07:01:11');
CREATE TABLE rincian_pengelompokan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rincian_rekening_id INTEGER NOT NULL,
            label TEXT NOT NULL,
            jenis TEXT NOT NULL DEFAULT 'pengelompokan' CHECK(jenis IN ('pengelompokan','pemaketan')),
            sumber_dana_id INTEGER,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (rincian_rekening_id) REFERENCES rincian_rekening(id),
            FOREIGN KEY (sumber_dana_id) REFERENCES sumber_dana(id)
        );
INSERT INTO rincian_pengelompokan VALUES(1,1,'x','pengelompokan',NULL,0,'2026-12-22 07:01:11');
INSERT INTO rincian_pengelompokan VALUES(2,2,'y','pengelompokan',NULL,0,'2026-12-22 07:01:11');
CREATE TABLE rincian_keterangan (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            rincian_pengelompokan_id INTEGER NOT NULL,
            label TEXT NOT NULL,
            urutan INTEGER NOT NULL DEFAULT 0,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (rincian_pengelompokan_id) REFERENCES rincian_pengelompokan(id)
        );
INSERT INTO rincian_keterangan VALUES(1,1,'x',0,'2026-12-22 07:01:11');
INSERT INTO rincian_keterangan VALUES(2,2,'y',0,'2026-12-22 07:01:11');
CREATE TABLE kode_barang (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kode TEXT NOT NULL UNIQUE,
            uraian TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP
        );
CREATE TABLE shs_rekening (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            shs_id INTEGER NOT NULL,
            kode_rekening TEXT NOT NULL,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (shs_id) REFERENCES shs(id) ON DELETE CASCADE
        );
CREATE TABLE rincian_item (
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
            pagu_indikatif_id INTEGER,
            FOREIGN KEY (rincian_keterangan_id) REFERENCES rincian_keterangan(id),
            FOREIGN KEY (shs_id) REFERENCES shs(id),
            FOREIGN KEY (pagu_indikatif_id) REFERENCES pagu_indikatif(id) ON DELETE SET NULL
        );
INSERT INTO rincian_item VALUES(1,1,NULL,'Kertas',NULL,0.100000000000000005,'rim',3.0,'kali',NULL,NULL,NULL,NULL,555.0,11.0,0.0,0,2,'2026-12-22 07:01:11',NULL);
INSERT INTO rincian_item VALUES(2,2,NULL,'Honor',NULL,1.0,'org',NULL,NULL,NULL,NULL,NULL,NULL,200.0,0.0,0.0,0,0,'2026-12-22 07:01:11',NULL);
INSERT INTO rincian_item VALUES(3,1,NULL,'Map',NULL,5.0,'buah',NULL,NULL,NULL,NULL,NULL,NULL,20.0,0.0,0.0,0,1,'2026-12-22 07:01:11',NULL);
CREATE TABLE anggaran (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tahun_anggaran_id INTEGER NOT NULL UNIQUE,
            tahap TEXT NOT NULL DEFAULT 'bebas'
                CHECK(tahap IN ('bebas','ppas','rka','perubahan')),
            catatan TEXT,
            created_at TEXT DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (tahun_anggaran_id) REFERENCES tahun_anggaran(id)
        );
INSERT INTO anggaran VALUES(1,1,'rka',NULL,'2026-12-22 07:01:11');
CREATE TABLE surat_edaran (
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
CREATE TABLE penetapan (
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
INSERT INTO penetapan VALUES(1,1,'DPA',NULL,NULL,NULL,'{"sub_kegiatan":[{"master_sub_kegiatan_id":1,"kode":"A","uraian":"Sub A","pagu":900,"total_rincian":100}]}',NULL,'2026-12-22 07:01:11');
INSERT INTO penetapan VALUES(2,1,'DPA','900/12',NULL,NULL,'{"anggaran":{"id":1,"tahap":"rka","tahun_anggaran_id":1},"sub_kegiatan":[{"ask_id":1,"bebas_shs":false,"keluaran":null,"kode":"A","lokasi":null,"master_sub_kegiatan_id":1,"pagu":1000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":20.0,"item_id":3,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"buah","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":100.0,"uraian":"Map","volume":5.0},{"harga":555.0,"item_id":1,"koef2":3.0,"koef3":null,"koef4":null,"ppn":11.0,"realisasi":0.0,"satuan":"rim","satuan2":"kali","satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":184.81500000000005,"uraian":"Kertas","volume":0.1}],"keterangan_id":1,"label":"x","total":284.81500000000005}],"label":"x","pengelompokan_id":1,"sumber_dana_id":null,"total":284.81500000000005}],"rekening_id":1,"rincian_rekening_id":1,"total":284.81500000000005,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":284.81500000000005,"uraian":"Sub A","waktu_pelaksanaan":null},{"ask_id":2,"bebas_shs":false,"keluaran":null,"kode":"B","lokasi":null,"master_sub_kegiatan_id":2,"pagu":2000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":200.0,"item_id":2,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"org","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":200.0,"uraian":"Honor","volume":1.0}],"keterangan_id":2,"label":"y","total":200.0}],"label":"y","pengelompokan_id":2,"sumber_dana_id":null,"total":200.0}],"rekening_id":1,"rincian_rekening_id":2,"total":200.0,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":200.0,"uraian":"Sub B","waktu_pelaksanaan":null}],"total_pagu":3000.0,"total_rincian":484.81500000000005,"versi":2}',3,'2026-12-22 07:01:11');
CREATE TABLE rekam (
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
INSERT INTO rekam VALUES(1,1,'manual','sebelum asistensi','bebas',3000.0,333.53309999999999,2,3,'{"anggaran":{"id":1,"tahap":"bebas","tahun_anggaran_id":1},"sub_kegiatan":[{"ask_id":1,"bebas_shs":false,"keluaran":null,"kode":"A","lokasi":null,"master_sub_kegiatan_id":1,"pagu":1000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":20.0,"item_id":3,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"buah","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":100.0,"uraian":"Map","volume":5.0},{"harga":100.7,"item_id":1,"koef2":3.0,"koef3":null,"koef4":null,"ppn":11.0,"realisasi":0.0,"satuan":"rim","satuan2":"kali","satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":33.533100000000005,"uraian":"Kertas","volume":0.1}],"keterangan_id":1,"label":"x","total":133.5331}],"label":"x","pengelompokan_id":1,"sumber_dana_id":null,"total":133.5331}],"rekening_id":1,"rincian_rekening_id":1,"total":133.5331,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":133.5331,"uraian":"Sub A","waktu_pelaksanaan":null},{"ask_id":2,"bebas_shs":false,"keluaran":null,"kode":"B","lokasi":null,"master_sub_kegiatan_id":2,"pagu":2000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":200.0,"item_id":2,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"org","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":200.0,"uraian":"Honor","volume":1.0}],"keterangan_id":2,"label":"y","total":200.0}],"label":"y","pengelompokan_id":2,"sumber_dana_id":null,"total":200.0}],"rekening_id":1,"rincian_rekening_id":2,"total":200.0,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":200.0,"uraian":"Sub B","waktu_pelaksanaan":null}],"total_pagu":3000.0,"total_rincian":333.5331,"versi":2}','2026-12-22 07:01:11');
INSERT INTO rekam VALUES(2,1,'otomatis','Tahap diubah: bebas → rka','rka',3000.0,484.815000000000054,2,3,'{"anggaran":{"id":1,"tahap":"rka","tahun_anggaran_id":1},"sub_kegiatan":[{"ask_id":1,"bebas_shs":false,"keluaran":null,"kode":"A","lokasi":null,"master_sub_kegiatan_id":1,"pagu":1000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":20.0,"item_id":3,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"buah","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":100.0,"uraian":"Map","volume":5.0},{"harga":555.0,"item_id":1,"koef2":3.0,"koef3":null,"koef4":null,"ppn":11.0,"realisasi":0.0,"satuan":"rim","satuan2":"kali","satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":184.81500000000005,"uraian":"Kertas","volume":0.1}],"keterangan_id":1,"label":"x","total":284.81500000000005}],"label":"x","pengelompokan_id":1,"sumber_dana_id":null,"total":284.81500000000005}],"rekening_id":1,"rincian_rekening_id":1,"total":284.81500000000005,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":284.81500000000005,"uraian":"Sub A","waktu_pelaksanaan":null},{"ask_id":2,"bebas_shs":false,"keluaran":null,"kode":"B","lokasi":null,"master_sub_kegiatan_id":2,"pagu":2000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":200.0,"item_id":2,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"org","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":200.0,"uraian":"Honor","volume":1.0}],"keterangan_id":2,"label":"y","total":200.0}],"label":"y","pengelompokan_id":2,"sumber_dana_id":null,"total":200.0}],"rekening_id":1,"rincian_rekening_id":2,"total":200.0,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":200.0,"uraian":"Sub B","waktu_pelaksanaan":null}],"total_pagu":3000.0,"total_rincian":484.81500000000005,"versi":2}','2026-12-22 07:01:11');
INSERT INTO rekam VALUES(3,1,'penetapan','Penetapan DPA nomor 900/12','rka',3000.0,484.815000000000054,2,3,'{"anggaran":{"id":1,"tahap":"rka","tahun_anggaran_id":1},"sub_kegiatan":[{"ask_id":1,"bebas_shs":false,"keluaran":null,"kode":"A","lokasi":null,"master_sub_kegiatan_id":1,"pagu":1000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":20.0,"item_id":3,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"buah","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":100.0,"uraian":"Map","volume":5.0},{"harga":555.0,"item_id":1,"koef2":3.0,"koef3":null,"koef4":null,"ppn":11.0,"realisasi":0.0,"satuan":"rim","satuan2":"kali","satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":184.81500000000005,"uraian":"Kertas","volume":0.1}],"keterangan_id":1,"label":"x","total":284.81500000000005}],"label":"x","pengelompokan_id":1,"sumber_dana_id":null,"total":284.81500000000005}],"rekening_id":1,"rincian_rekening_id":1,"total":284.81500000000005,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":284.81500000000005,"uraian":"Sub A","waktu_pelaksanaan":null},{"ask_id":2,"bebas_shs":false,"keluaran":null,"kode":"B","lokasi":null,"master_sub_kegiatan_id":2,"pagu":2000.0,"rekening":[{"kode":"5.1.02","pengelompokan":[{"jenis":"pengelompokan","keterangan":[{"item":[{"harga":200.0,"item_id":2,"koef2":null,"koef3":null,"koef4":null,"ppn":0.0,"realisasi":0.0,"satuan":"org","satuan2":null,"satuan3":null,"satuan4":null,"shs_id":null,"spesifikasi":null,"total":200.0,"uraian":"Honor","volume":1.0}],"keterangan_id":2,"label":"y","total":200.0}],"label":"y","pengelompokan_id":2,"sumber_dana_id":null,"total":200.0}],"rekening_id":1,"rincian_rekening_id":2,"total":200.0,"uraian":"Belanja"}],"sumber_dana_id":null,"target_keluaran":null,"total_rincian":200.0,"uraian":"Sub B","waktu_pelaksanaan":null}],"total_pagu":3000.0,"total_rincian":484.81500000000005,"versi":2}','2026-12-22 07:01:11');
CREATE TABLE anggaran_sub_kegiatan (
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
INSERT INTO anggaran_sub_kegiatan VALUES(1,1,1,1000.0,NULL,NULL,NULL,NULL,NULL,0,'2026-12-22 07:01:11');
INSERT INTO anggaran_sub_kegiatan VALUES(2,1,2,2000.0,NULL,NULL,NULL,NULL,NULL,0,'2026-12-22 07:01:11');
CREATE TABLE IF NOT EXISTS "rincian_rekening" (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                anggaran_sub_kegiatan_id INTEGER NOT NULL,
                rekening_id INTEGER NOT NULL,
                urutan INTEGER NOT NULL DEFAULT 0,
                created_at TEXT DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (anggaran_sub_kegiatan_id) REFERENCES anggaran_sub_kegiatan(id),
                FOREIGN KEY (rekening_id) REFERENCES rekening(id)
            );
INSERT INTO rincian_rekening VALUES(1,1,1,0,'2026-12-22 07:01:11');
INSERT INTO rincian_rekening VALUES(2,2,1,0,'2026-12-22 07:01:11');
CREATE TABLE IF NOT EXISTS "jejak_rekam" (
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
INSERT INTO jejak_rekam VALUES(1,1,'penetapan',2,'tetapkan',NULL,NULL,'Ditetapkan sebagai DPA','info','2026-12-22 07:01:11');
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('migrasi',15);
INSERT INTO sqlite_sequence VALUES('tahun_anggaran',1);
INSERT INTO sqlite_sequence VALUES('master_program',1);
INSERT INTO sqlite_sequence VALUES('master_kegiatan',1);
INSERT INTO sqlite_sequence VALUES('master_sub_kegiatan',2);
INSERT INTO sqlite_sequence VALUES('rekening',1);
INSERT INTO sqlite_sequence VALUES('rincian_pengelompokan',2);
INSERT INTO sqlite_sequence VALUES('rincian_keterangan',2);
INSERT INTO sqlite_sequence VALUES('rincian_item',3);
INSERT INTO sqlite_sequence VALUES('anggaran',1);
INSERT INTO sqlite_sequence VALUES('surat_edaran',0);
INSERT INTO sqlite_sequence VALUES('penetapan',2);
INSERT INTO sqlite_sequence VALUES('anggaran_sub_kegiatan',2);
INSERT INTO sqlite_sequence VALUES('rincian_rekening',2);
INSERT INTO sqlite_sequence VALUES('jejak_rekam',1);
INSERT INTO sqlite_sequence VALUES('rekam',3);
CREATE INDEX idx_kode_barang_kode ON kode_barang(kode);
CREATE INDEX idx_shs_rekening_shs ON shs_rekening(shs_id);
CREATE INDEX idx_shs_rekening_kode ON shs_rekening(kode_rekening);
CREATE INDEX idx_rekam_anggaran ON rekam(anggaran_id);
CREATE TRIGGER rekam_tidak_bisa_diubah
        BEFORE UPDATE ON rekam
        BEGIN
            SELECT RAISE(ABORT, 'Rekam bersifat tetap dan tidak bisa diubah');
        END;
COMMIT;
