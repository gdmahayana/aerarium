use rusqlite::{backup::{Backup, StepResult}, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::db;

/// Isi database secara ringkas, supaya operator bisa mengenali cadangan sebelum memulihkannya.
#[derive(Debug, Serialize, PartialEq)]
pub struct IsiData {
    pub tahun: Vec<IsiTahun>,
    pub jumlah_rekam: i64,
    pub jumlah_shs: i64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct IsiTahun {
    pub tahun: i64,
    pub jumlah_sub_kegiatan: i64,
    pub jumlah_item: i64,
    pub total_pagu: f64,
}

/// Cadangan terakhir yang dibuat lewat tombol. Dicatat di luar database, supaya
/// catatannya tidak ikut mundur saat cadangan lama dipulihkan.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadanganTerakhir {
    /// UTC, "YYYY-MM-DD HH:MM:SS"
    pub waktu: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct SalinanOtomatis {
    pub path: String,
    /// "pembaruan" atau "pemulihan": kejadian yang membuat salinan ini
    pub sebab: &'static str,
    pub waktu: String,
    pub ukuran: u64,
}

#[derive(Debug, Serialize)]
pub struct InfoCadangan {
    pub terakhir: Option<CadanganTerakhir>,
    pub isi: IsiData,
    pub salinan: Vec<SalinanOtomatis>,
}

fn catatan(db_path: &Path) -> PathBuf {
    db_path.with_file_name("cadangan.json")
}

pub fn terakhir(db_path: &Path) -> Option<CadanganTerakhir> {
    serde_json::from_slice(&std::fs::read(catatan(db_path)).ok()?).ok()
}

pub fn info(conn: &Connection, db_path: &Path) -> Result<InfoCadangan, String> {
    Ok(InfoCadangan {
        terakhir: terakhir(db_path),
        isi: isi_data(conn).map_err(|e| e.to_string())?,
        salinan: salinan_otomatis(conn, db_path)?,
    })
}

fn isi_data(conn: &Connection) -> rusqlite::Result<IsiData> {
    let hitung = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    let tahun = conn
        .prepare(
            "SELECT ta.tahun, COUNT(s.id), COALESCE(SUM(s.pagu), 0), COALESCE(SUM((
                 SELECT COUNT(*) FROM rincian_item ri
                 JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
                 JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
                 JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
                 WHERE rr.anggaran_sub_kegiatan_id = s.id)), 0)
             FROM tahun_anggaran ta
             LEFT JOIN anggaran a ON a.tahun_anggaran_id = ta.id
             LEFT JOIN anggaran_sub_kegiatan s ON s.anggaran_id = a.id
             GROUP BY ta.id ORDER BY ta.tahun DESC",
        )?
        .query_map([], |r| {
            Ok(IsiTahun {
                tahun: r.get(0)?,
                jumlah_sub_kegiatan: r.get(1)?,
                total_pagu: r.get(2)?,
                jumlah_item: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(IsiData {
        tahun,
        jumlah_rekam: hitung("SELECT COUNT(*) FROM rekam")?,
        jumlah_shs: hitung("SELECT COUNT(*) FROM shs")?,
    })
}

/// Salinan yang dibuat Aerarium sendiri di folder database, terbaru di atas.
fn salinan_otomatis(conn: &Connection, db_path: &Path) -> Result<Vec<SalinanOtomatis>, String> {
    let (Some(folder), Some(nama_db)) = (db_path.parent(), db_path.file_name()) else {
        return Ok(vec![]);
    };
    let awalan = format!("{}.", nama_db.to_string_lossy());
    let mut hasil = Vec::new();
    for berkas in std::fs::read_dir(folder).map_err(|e| e.to_string())?.flatten() {
        let nama = berkas.file_name().to_string_lossy().into_owned();
        let Some(akhiran) = nama.strip_prefix(&awalan) else { continue };
        if akhiran.ends_with("-journal") {
            continue;
        }
        let sebab = if akhiran.starts_with("sebelum-pulih-") {
            "pemulihan"
        } else if akhiran.starts_with("bak-v") || akhiran.starts_with("backup_pre_v") {
            "pembaruan"
        } else {
            continue;
        };
        let Ok(meta) = berkas.metadata() else { continue };
        let detik = meta
            .modified()
            .ok()
            .and_then(|w| w.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        let waktu = conn
            .query_row("SELECT datetime(?1, 'unixepoch')", [detik], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        hasil.push(SalinanOtomatis {
            path: berkas.path().to_string_lossy().into_owned(),
            sebab,
            waktu,
            ukuran: meta.len(),
        });
    }
    hasil.sort_by(|a, b| b.waktu.cmp(&a.waktu).then_with(|| b.path.cmp(&a.path)));
    Ok(hasil)
}

/// File kerja yang dihapus lagi apa pun hasilnya. Jurnalnya ikut dihapus, karena
/// SQLite akan memutar jurnal yang tertinggal ke file baru yang namanya sama.
struct Sementara(PathBuf);

impl Sementara {
    fn baru(path: PathBuf) -> Self {
        let s = Self(path);
        s.bersihkan();
        s
    }
    fn bersihkan(&self) {
        std::fs::remove_file(&self.0).ok();
        std::fs::remove_file(format!("{}-journal", self.0.display())).ok();
    }
}

impl Drop for Sementara {
    fn drop(&mut self) {
        self.bersihkan();
    }
}

fn file_sama(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn utuh(conn: &Connection) -> bool {
    conn.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))
        .is_ok_and(|h| h == "ok")
}

fn buka_baca(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
}

/// Simpan seluruh isi database ke satu file. File lama di `tujuan` baru diganti
/// setelah salinan yang baru selesai ditulis dan terbukti bisa dibaca.
pub fn cadangkan(conn: &Connection, db_path: &Path, tujuan: &Path) -> Result<CadanganTerakhir, String> {
    if file_sama(tujuan, db_path) {
        return Err("Itu file data yang sedang dipakai Aerarium. Pilih nama atau folder lain.".into());
    }
    let gagal = |e: &dyn std::fmt::Display| format!("Cadangan tidak tersimpan: {e}");

    let mut nama = tujuan.file_name().ok_or("Nama file cadangan kosong")?.to_os_string();
    nama.push(".sementara");
    let sementara = Sementara::baru(tujuan.with_file_name(nama));
    conn.execute("VACUUM INTO ?1", [sementara.0.to_string_lossy()]).map_err(|e| gagal(&e))?;

    // Pastikan sudah sampai di flashdisk, bukan hanya di memori, sebelum dinyatakan berhasil
    std::fs::OpenOptions::new()
        .write(true)
        .open(&sementara.0)
        .and_then(|f| f.sync_all())
        .map_err(|e| gagal(&e))?;
    if !buka_baca(&sementara.0).is_ok_and(|c| utuh(&c)) {
        return Err(gagal(&"file yang baru ditulis tidak bisa dibaca ulang. Coba simpan di tempat lain."));
    }
    std::fs::rename(&sementara.0, tujuan).map_err(|e| gagal(&e))?;

    let catat = CadanganTerakhir {
        waktu: conn
            .query_row("SELECT datetime('now')", [], |r| r.get(0))
            .map_err(|e| e.to_string())?,
        path: tujuan.to_string_lossy().into_owned(),
    };
    // Cadangannya sudah jadi, jadi gagal mencatat waktunya bukan kegagalan
    if let Ok(json) = serde_json::to_vec_pretty(&catat) {
        std::fs::write(catatan(db_path), json).ok();
    }
    Ok(catat)
}

/// Salin cadangan ke folder database lalu bawa ke skema terbaru, tanpa menyentuh
/// file aslinya maupun data yang sedang dipakai. Koneksinya di urutan kedua supaya
/// ditutup lebih dulu; Windows menolak menghapus file yang masih terbuka.
fn siapkan_salinan(sumber: &Path, db_path: &Path) -> Result<(Sementara, Connection), String> {
    const BUKAN: &str = "File ini bukan cadangan Aerarium, atau isinya rusak.";
    if file_sama(sumber, db_path) {
        return Err("Itu file data yang sedang dipakai Aerarium, bukan cadangan.".into());
    }
    let sementara = Sementara::baru(db_path.with_file_name("pulih-sementara.db"));
    std::fs::copy(sumber, &sementara.0).map_err(|e| format!("File cadangan tidak bisa dibaca: {e}"))?;
    // Salinan dari flashdisk atau file baca-saja tetap harus bisa dimigrasikan
    #[allow(clippy::permissions_set_readonly_false)]
    if let Ok(meta) = std::fs::metadata(&sementara.0) {
        let mut izin = meta.permissions();
        if izin.readonly() {
            izin.set_readonly(false);
            std::fs::set_permissions(&sementara.0, izin).ok();
        }
    }

    let mut conn = Connection::open(&sementara.0).map_err(|_| BUKAN)?;
    let versi: i64 = conn
        .query_row("SELECT COALESCE(MAX(versi), 0) FROM migrasi", [], |r| r.get(0))
        .map_err(|_| BUKAN)?;
    if !utuh(&conn) || conn.prepare("SELECT tahun FROM tahun_anggaran").is_err() {
        return Err(BUKAN.into());
    }
    if versi > db::VERSI_TERBARU {
        return Err("Cadangan ini dibuat oleh Aerarium yang lebih baru. Perbarui Aerarium di komputer ini dulu, lalu pulihkan lagi.".into());
    }
    db::siapkan(&conn, None)
        .and_then(|_| super::nomenklatur::pasang_katalog_bawaan(&mut conn))
        .map_err(|e| format!("Cadangan ini tidak bisa disesuaikan dengan Aerarium yang sekarang: {e}"))?;
    Ok((sementara, conn))
}

pub fn periksa(sumber: &Path, db_path: &Path) -> Result<IsiData, String> {
    let (_sementara, salinan) = siapkan_salinan(sumber, db_path)?;
    isi_data(&salinan).map_err(|e| e.to_string())
}

/// Ganti seluruh isi database dengan isi cadangan. Isi yang sekarang disalin dulu
/// ke `aerarium.db.sebelum-pulih-...`; path salinan itu yang dikembalikan.
pub fn pulihkan(conn: &mut Connection, sumber: &Path, db_path: &Path) -> Result<PathBuf, String> {
    let (_sementara, salinan) = siapkan_salinan(sumber, db_path)?;

    let cap: String = conn
        .query_row("SELECT strftime('%Y%m%d-%H%M%S', 'now', 'localtime')", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let sebelum = db::path_kosong(&format!("{}.sebelum-pulih-{cap}", db_path.display()));
    if conn.execute("VACUUM INTO ?1", [sebelum.to_string_lossy()]).is_err() {
        // Database yang rusak tidak bisa di-VACUUM, padahal justru itu yang perlu dipulihkan
        std::fs::copy(db_path, &sebelum)
            .map_err(|e| format!("Data tidak diubah, karena isi yang sekarang tidak bisa disalin dulu: {e}"))?;
    }

    // Satu langkah berarti satu transaksi: isinya berganti semua atau tidak sama sekali
    let hasil = Backup::new(&salinan, conn).and_then(|b| b.step(-1));
    match hasil {
        Ok(StepResult::Done) => Ok(sebelum),
        Ok(_) => Err("Data tidak diubah, karena masih dipakai proses lain. Coba lagi sebentar.".into()),
        Err(e) => Err(format!("Data tidak diubah: {e}")),
    }
}
