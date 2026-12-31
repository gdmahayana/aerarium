mod db;
mod commands;
mod models;

use commands::ancer_ancer;
use commands::anggaran as ang;
use commands::prakiraan_maju;
use commands::import_ssh::{
    import_shs_from_excel, search_shs as search_shs_cmd,
    tambah_shs_manual as tambah_shs_cmd,
    get_kode_barang as get_kode_barang_cmd, get_shs_rekening as get_shs_rekening_cmd,
    ImportResult,
};
use commands::export::{export_shs_rencana as export_shs_rencana_cmd, export_shs_resmi as export_shs_resmi_cmd, export_kertas_kerja as export_kertas_kerja_cmd};
use commands::rincian as rin;
use commands::ruang_kerja as rk;
use models::ruang_kerja::{HasilMuat, RuangKerja, UjiCoba};
use commands::kegiatan as keg;
use models::kegiatan::{
    TambahMasterProgramInput, TambahMasterKegiatanInput,
    TambahMasterSubKegiatanInput, TambahAnggaranSubKegiatanInput,
};
use models::rincian::{
    TambahSumberDanaInput, TambahRincianRekeningInput,
    TambahRincianPengelompokanInput, TambahRincianKeteranganInput,
    TambahRincianItemInput,
};
use models::anggaran::{BuatSuratEdaranInput, DasarHukum, TetapkanInput};
use commands::nama_tahun;
use commands::tahun_anggaran as ta;
use models::tahun_anggaran::TambahTahunAnggaranInput;

/// Untuk perintah yang hanya membaca. Perintah itu ditandai `command(async)` supaya jalan di
/// luar thread utama dan jendela tidak membeku. Transaksinya membuat semua kueri melihat isi
/// yang sama walaupun ada perintah lain yang sedang menyimpan.
fn baca<T>(isi: impl FnOnce(&rusqlite::Connection) -> Result<T, String>) -> Result<T, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    isi(&tx)
}

/// Tahun yang nama dan indikatornya dipakai perintah tanpa anggaran, misalnya Master Data
fn tahun_aktif(conn: &rusqlite::Connection) -> Result<i64, String> {
    nama_tahun::tahun_aktif(conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You have been greeted from Rust!", name)
}

// ── Anggaran ──────────────────────────────────────────────────────────────────

#[tauri::command]
fn get_anggaran(tahun_anggaran_id: i64) -> Result<models::anggaran::Anggaran, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::get_or_create(&conn, tahun_anggaran_id)
}

#[tauri::command]
fn update_tahap_anggaran(id: i64, tahap: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::update_tahap(&conn, id, &tahap)
}

#[tauri::command]
fn update_catatan_anggaran(id: i64, catatan: Option<String>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::update_catatan(&conn, id, catatan)
}

#[tauri::command]
fn get_dashboard_summary(tahun_anggaran_id: i64) -> Result<(f64, f64, i64), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::get_dashboard_summary(&conn, tahun_anggaran_id)
}

// ── Surat Edaran ──────────────────────────────────────────────────────────────

#[tauri::command]
fn get_surat_edaran(anggaran_id: i64) -> Result<Vec<models::anggaran::SuratEdaran>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::get_surat_edaran(&conn, anggaran_id)
}

#[tauri::command]
fn buat_surat_edaran(input: BuatSuratEdaranInput) -> Result<models::anggaran::SuratEdaran, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::buat_surat_edaran(&conn, input)
}

#[tauri::command]
fn hapus_surat_edaran(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::hapus_surat_edaran(&conn, id)
}

// ── Penetapan ─────────────────────────────────────────────────────────────────

#[tauri::command]
fn get_penetapan(anggaran_id: i64) -> Result<Vec<models::anggaran::Penetapan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::get_penetapan(&conn, anggaran_id)
}

#[tauri::command]
fn tetapkan(input: TetapkanInput) -> Result<models::anggaran::Penetapan, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::tetapkan(&conn, input)
}

#[tauri::command]
fn perbaiki_dasar_hukum(id: i64, dasar: DasarHukum) -> Result<models::anggaran::Penetapan, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::perbaiki_dasar_hukum(&conn, id, dasar)
}

#[tauri::command]
fn bandingkan_penetapan(id_a: i64, id_b: i64) -> Result<commands::anggaran::PerbandinganResult, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ang::bandingkan_penetapan(&conn, id_a, id_b)
}

/// Apa saja yang bergeser dari `a` ke `b` dan siapa yang perlu menyetujuinya
#[tauri::command(async)]
fn periksa_pergeseran(
    a: commands::bandingkan::Sumber, b: commands::bandingkan::Sumber,
) -> Result<commands::pergeseran::HasilPergeseran, String> {
    baca(|conn| commands::pergeseran::periksa(conn, a, b))
}

// ── Rekam & Uji Coba ─────────────────────────────────────────────────────────

#[tauri::command(async)]
fn get_ruang_kerja(anggaran_id: i64) -> Result<RuangKerja, String> {
    baca(|conn| rk::get_ruang_kerja(conn, anggaran_id))
}

#[tauri::command]
fn get_uji_coba_aktif(anggaran_id: i64) -> Result<Option<UjiCoba>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::get_uji_coba_aktif(&conn, anggaran_id)
}

#[tauri::command]
fn rekam(anggaran_id: i64, pesan: Option<String>) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::rekam(&conn, anggaran_id, pesan)
}

#[tauri::command]
fn pulihkan_rekam(id: i64) -> Result<HasilMuat, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::pulihkan_rekam(&conn, id)
}

#[tauri::command]
fn hapus_rekam(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::hapus_rekam(&conn, id)
}

#[tauri::command]
fn buat_uji_coba(anggaran_id: i64, nama: String, dari_rekam_id: Option<i64>) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::buat_uji_coba(&conn, anggaran_id, &nama, dari_rekam_id)
}

#[tauri::command]
fn pindah_uji_coba(anggaran_id: i64, uji_coba_id: Option<i64>) -> Result<HasilMuat, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::pindah_uji_coba(&conn, anggaran_id, uji_coba_id)
}

#[tauri::command]
fn ubah_nama_uji_coba(id: i64, nama: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::ubah_nama_uji_coba(&conn, id, &nama)
}

#[tauri::command(async)]
fn get_perubahan_uji_coba(id: i64) -> Result<commands::terapkan::DaftarPerubahan, String> {
    // Tidak lewat `baca`: perhitungannya memuat isi uji coba dalam transaksinya sendiri
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::terapkan::get_perubahan(&conn, id)
}

#[tauri::command]
fn terapkan_uji_coba(id: i64, pilihan: Vec<String>) -> Result<HasilMuat, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::terapkan::terapkan(&conn, id, &pilihan)
}

#[tauri::command]
fn buang_uji_coba(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::buang_uji_coba(&conn, id)
}

// ── SHS ──────────────────────────────────────────────────────────────────────

#[tauri::command]
fn tambah_shs(tahun_anggaran_id: i64, jenis: String, sumber: String, kode: String, uraian: String, spesifikasi: Option<String>, satuan: String, harga: f64, kode_rekening: Option<String>) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    tambah_shs_cmd(&conn, tahun_anggaran_id, &jenis, &sumber, &kode, &uraian, spesifikasi.as_deref(), &satuan, harga, kode_rekening.as_deref())
}

#[tauri::command]
fn hapus_shs(ids: Vec<i64>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tautan_shs::hapus_shs(&conn, &ids)
}

#[tauri::command(async)]
fn get_selisih_harga_shs(anggaran_id: i64) -> Result<Vec<commands::tautan_shs::SelisihHarga>, String> {
    baca(|conn| commands::tautan_shs::get_selisih_harga(conn, anggaran_id))
}

#[tauri::command]
fn terapkan_harga_shs(anggaran_id: i64, item_ids: Vec<i64>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tautan_shs::terapkan_harga(&conn, anggaran_id, &item_ids)
}

#[tauri::command]
async fn import_shs(file_path: String, tahun_anggaran_id: i64, jenis: String) -> Result<ImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let conn = db::init_db().map_err(|e| e.to_string())?;
        let mut hasil = import_shs_from_excel(&conn, &file_path, tahun_anggaran_id, &jenis)?;
        // Usulan yang harganya sudah terbit tidak perlu lagi ada di SHS rencana
        commands::usulan_shs::sinkron(&conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
        hasil.usulan = commands::usulan_shs::ringkas(&conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
        Ok(hasil)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_shs_rekening(shs_id: i64) -> Result<Vec<String>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    get_shs_rekening_cmd(&conn, shs_id)
}

#[tauri::command(async)]
fn search_shs(tahun_anggaran_id: i64, query: String, sumber: String, kode_rekening: Option<String>, limit: Option<i64>) -> Result<Vec<commands::import_ssh::ShsItem>, String> {
    baca(|conn| search_shs_cmd(conn, tahun_anggaran_id, &query, &sumber, kode_rekening.as_deref(), limit.unwrap_or(20)))
}

#[tauri::command(async)]
fn get_kode_barang() -> Result<Vec<(i64, String, String)>, String> {
    baca(|conn| get_kode_barang_cmd(conn))
}

#[tauri::command]
fn tambah_kode_barang(kode: String, uraian: String) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO kode_barang (kode, uraian) VALUES (?1, ?2) ON CONFLICT(kode) DO UPDATE SET uraian = excluded.uraian",
        rusqlite::params![kode, uraian],
    ).map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
fn hapus_kode_barang(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM kode_barang WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
fn get_ringkasan_shs(tahun_anggaran_id: i64) -> Result<commands::import_ssh::RingkasanShs, String> {
    baca(|conn| commands::import_ssh::ringkasan_shs(conn, tahun_anggaran_id).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
fn get_halaman_shs(tahun_anggaran_id: i64, sumber: String, jenis: String, cari: String, halaman: i64, per_halaman: i64) -> Result<commands::import_ssh::HalamanShs, String> {
    baca(|conn| {
        commands::import_ssh::halaman_shs(conn, tahun_anggaran_id, &sumber, &jenis, &cari, halaman, per_halaman)
            .map_err(|e| e.to_string())
    })
}

// ── Export ────────────────────────────────────────────────────────────────────

#[tauri::command]
fn export_shs_rencana(tahun_anggaran_id: i64, output_path: String) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    export_shs_rencana_cmd(&conn, tahun_anggaran_id, &output_path)
}

#[tauri::command]
fn export_shs_resmi(tahun_anggaran_id: i64, output_path: String) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    export_shs_resmi_cmd(&conn, tahun_anggaran_id, &output_path)
}

#[tauri::command]
fn export_kertas_kerja(anggaran_id: i64, output_path: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    export_kertas_kerja_cmd(&conn, anggaran_id, &output_path)
}

// ── Usulan SHS ────────────────────────────────────────────────────────────────

#[tauri::command]
fn get_daftar_kelompok_aset() -> &'static [commands::usulan_shs::KelompokAset] {
    commands::usulan_shs::daftar_kelompok()
}

#[tauri::command]
fn get_usulan_shs(tahun_anggaran_id: i64) -> Result<Vec<commands::usulan_shs::Usulan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::sinkron(&conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
    commands::usulan_shs::semua(&conn, tahun_anggaran_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn buat_usulan_shs(tahun_anggaran_id: i64) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::buat(&conn, tahun_anggaran_id)
}

#[tauri::command]
fn impor_usulan_shs(tahun_anggaran_id: i64, file_path: String) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::berkas_usulan::impor(&conn, tahun_anggaran_id, &file_path)
}

#[tauri::command]
fn simpan_usulan_shs(usulan: commands::usulan_shs::Usulan) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::simpan(&conn, &usulan)
}

#[tauri::command]
fn get_harga_resmi(tahun_anggaran_id: i64, uraian: String, spesifikasi: String, satuan: String) -> Result<Vec<commands::usulan_shs::HargaResmi>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::cari_harga_resmi(&conn, tahun_anggaran_id, &uraian, &spesifikasi, &satuan).map_err(|e| e.to_string())
}

#[tauri::command]
fn pilih_shs_terbit(tahun_anggaran_id: i64, unik: String, resmi_id: Option<i64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::pilih_terbit(&conn, tahun_anggaran_id, &unik, resmi_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn hapus_usulan_shs(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::usulan_shs::hapus(&conn, id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn get_calon_usulan_shs(anggaran_id: i64) -> Result<commands::usulan_shs::DaftarCalon, String> {
    baca(|conn| commands::usulan_shs::calon(conn, anggaran_id).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
fn get_kode_shs_terbit(anggaran_id: i64) -> Result<Vec<commands::usulan_shs::KodeTerbit>, String> {
    baca(|conn| commands::usulan_shs::kode_terbit(conn, anggaran_id))
}

#[tauri::command(async)]
fn get_saran_kelompok_aset(tahun_anggaran_id: i64) -> Result<Vec<commands::usulan_shs::Saran>, String> {
    baca(|conn| commands::usulan_shs::saran(conn, tahun_anggaran_id).map_err(|e| e.to_string()))
}

#[tauri::command]
fn export_usulan_shs(id: i64, output_path: String) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::berkas_usulan::ekspor(&conn, id, &output_path)
}

// ── Cadangan Data ────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn get_info_cadangan() -> Result<commands::cadangan::InfoCadangan, String> {
    baca(|conn| commands::cadangan::info(conn, &db::get_db_path()))
}

#[tauri::command]
fn get_cadangan_terakhir() -> Option<commands::cadangan::CadanganTerakhir> {
    commands::cadangan::terakhir(&db::get_db_path())
}

#[tauri::command(async)]
fn cadangkan_data(output_path: String) -> Result<commands::cadangan::CadanganTerakhir, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cadangan::cadangkan(&conn, &db::get_db_path(), output_path.as_ref())
}

#[tauri::command(async)]
fn atur_cadangan_otomatis(folder: Option<String>) -> Result<(), String> {
    commands::cadangan::atur_otomatis(&db::get_db_path(), folder)
}

#[tauri::command(async)]
fn jalankan_cadangan_otomatis() -> Result<Option<commands::cadangan::Otomatis>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cadangan::jalankan_otomatis(&conn, &db::get_db_path())
}

#[tauri::command(async)]
fn periksa_cadangan(file_path: String) -> Result<commands::cadangan::IsiData, String> {
    commands::cadangan::periksa(file_path.as_ref(), &db::get_db_path())
}

#[tauri::command(async)]
fn pulihkan_data(file_path: String) -> Result<(), String> {
    let mut conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cadangan::pulihkan(&mut conn, file_path.as_ref(), &db::get_db_path()).map(|_| ())
}

// ── Prakiraan Maju ────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn get_prakiraan_maju(anggaran_id: i64) -> Result<prakiraan_maju::Prakiraan, String> {
    baca(|conn| prakiraan_maju::get(conn, anggaran_id))
}

#[tauri::command]
fn simpan_persen_prakiraan(anggaran_id: i64, persen: prakiraan_maju::PerJenis) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    prakiraan_maju::simpan_persen(&conn, anggaran_id, &persen)
}

#[tauri::command]
fn simpan_nilai_prakiraan(anggaran_id: i64, nilai: Vec<(i64, Option<f64>)>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    prakiraan_maju::simpan_nilai(&conn, anggaran_id, &nilai)
}

#[tauri::command(async)]
fn baca_tempelan_prakiraan(anggaran_id: i64, teks: String) -> Result<prakiraan_maju::Tempelan, String> {
    baca(|conn| prakiraan_maju::baca_tempelan(conn, anggaran_id, &teks))
}

#[tauri::command(async)]
fn export_prakiraan_maju(anggaran_id: i64, output_path: String) -> Result<usize, String> {
    baca(|conn| prakiraan_maju::ekspor(conn, anggaran_id, &output_path))
}

// ── Tahun Anggaran ───────────────────────────────────────────────────────────

#[tauri::command]
fn get_tahun_anggaran() -> Result<Vec<models::tahun_anggaran::TahunAnggaran>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ta::get_all(&conn)
}

#[tauri::command]
fn tambah_tahun_anggaran(input: TambahTahunAnggaranInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ta::tambah(&conn, input)
}

#[tauri::command]
fn set_tahun_anggaran_aktif(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ta::set_aktif(&conn, id)
}

#[tauri::command]
fn hapus_tahun_anggaran(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ta::hapus(&conn, id)
}

// ── Rekening ─────────────────────────────────────────────────────────────────

#[derive(serde::Serialize, serde::Deserialize)]
struct RekeningItem { id: i64, kode: String, uraian: String, level: i32 }

#[tauri::command(async)]
fn get_semua_rekening() -> Result<Vec<RekeningItem>, String> {
    baca(|conn| {
        let mut stmt = conn.prepare(&format!("SELECT r.id, r.kode, {}, r.level FROM rekening r ORDER BY r.kode", nama_tahun::uraian("rekening", "r", "?1")))
            .map_err(|e| e.to_string())?;
        let rows = stmt.query_map([tahun_aktif(conn)?], |row| Ok(RekeningItem {
            id: row.get(0)?, kode: row.get(1)?, uraian: row.get(2)?, level: row.get(3)?,
        })).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok()).collect();
        Ok(rows)
    })
}

#[tauri::command(async)]
fn periksa_referensi_sipd(tahun_anggaran_id: i64, berkas: Vec<commands::referensi_sipd::Opsi>) -> Result<Vec<commands::referensi_sipd::HasilBerkas>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::referensi_sipd::periksa(&conn, tahun_anggaran_id, &berkas)
}

#[tauri::command(async)]
fn impor_referensi_sipd(tahun_anggaran_id: i64, berkas: Vec<commands::referensi_sipd::Opsi>) -> Result<Vec<commands::referensi_sipd::HasilBerkas>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::referensi_sipd::impor(&conn, tahun_anggaran_id, &berkas)
}

#[tauri::command(async)]
fn get_daftar_satuan() -> Result<Vec<String>, String> {
    baca(commands::referensi_sipd::daftar_satuan)
}

#[tauri::command(async)]
fn get_nama_rekening() -> Result<std::collections::HashMap<String, String>, String> {
    baca(|conn| commands::rekening::Kamus::muat(conn, tahun_aktif(conn)?).map(|k| k.semua()).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
fn get_pohon_kode(tahun_anggaran_id: i64) -> Result<Vec<commands::rujukan_kode::Simpul>, String> {
    baca(|conn| commands::rujukan_kode::pohon(conn, tahun_anggaran_id).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
fn get_rinci_kode(tahun_anggaran_id: i64, kode: String) -> Result<Option<commands::rujukan_kode::Rinci>, String> {
    baca(|conn| commands::rujukan_kode::rinci(conn, tahun_anggaran_id, &kode).map_err(|e| e.to_string()))
}

#[tauri::command(async)]
fn cari_shs_kode(tahun_anggaran_id: i64, kata: String) -> Result<Vec<commands::rujukan_kode::ShsRingkas>, String> {
    baca(|conn| commands::rujukan_kode::cari_shs(conn, tahun_anggaran_id, &kata).map_err(|e| e.to_string()))
}

#[tauri::command]
fn import_rekening_bulk(data: Vec<(String, String)>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    let mut count = 0;
    for (kode, uraian) in &data {
        if kode.trim().is_empty() || uraian.trim().is_empty() { continue; }
        let (_, baru, dinamai) = commands::rekening::simpan(&conn, kode, uraian).map_err(|e| e.to_string())?;
        if baru || dinamai { count += 1; }
    }
    Ok(count)
}

#[tauri::command]
fn hapus_rekening(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM rekening WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn cari_rekening(query: String) -> Result<Vec<(i64, String, String)>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::rekening::cari_belanja(&conn, tahun_aktif(&conn)?, &query).map_err(|e| e.to_string())
}

#[tauri::command]
fn update_rekening_uraian(id: i64, uraian: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    nama_tahun::ubah(&tx, "rekening", id, tahun_aktif(&tx)?, "uraian", &uraian).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

#[tauri::command]
fn cari_atau_buat_rekening(kode: String, uraian: String) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::rekening::simpan(&conn, &kode, &uraian)
        .map(|(id, ..)| id)
        .map_err(|e| format!("Gagal buat rekening: {}", e))
}

// ── Master Program/Kegiatan/Sub Kegiatan ─────────────────────────────────────

#[tauri::command]
fn get_master_program() -> Result<Vec<models::kegiatan::MasterProgram>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_master_program(&conn, tahun_aktif(&conn)?)
}

#[tauri::command]
fn tambah_master_program(input: TambahMasterProgramInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::tambah_master_program(&conn, input)
}

#[tauri::command]
fn toggle_master_program(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::toggle_master_program(&conn, id)
}

#[tauri::command]
fn hapus_master_program(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::hapus_master_program(&conn, id)
}

#[tauri::command]
fn get_master_kegiatan(master_program_id: i64) -> Result<Vec<models::kegiatan::MasterKegiatan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_master_kegiatan(&conn, tahun_aktif(&conn)?, master_program_id)
}

#[tauri::command]
fn tambah_master_kegiatan(input: TambahMasterKegiatanInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::tambah_master_kegiatan(&conn, input)
}

#[tauri::command]
fn toggle_master_kegiatan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::toggle_master_kegiatan(&conn, id)
}

#[tauri::command]
fn hapus_master_kegiatan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::hapus_master_kegiatan(&conn, id)
}

#[tauri::command]
fn get_master_sub_kegiatan(master_kegiatan_id: i64) -> Result<Vec<models::kegiatan::MasterSubKegiatan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_master_sub_kegiatan(&conn, tahun_aktif(&conn)?, master_kegiatan_id)
}

#[tauri::command]
fn get_master_sub_kegiatan_aktif() -> Result<Vec<models::kegiatan::MasterSubKegiatan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_master_sub_kegiatan_aktif(&conn, tahun_aktif(&conn)?)
}

#[tauri::command]
fn tambah_master_sub_kegiatan(input: TambahMasterSubKegiatanInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::tambah_master_sub_kegiatan(&conn, input)
}

#[tauri::command]
fn update_kinerja_sub_kegiatan(id: i64, kinerja: String, indikator: String, satuan: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::update_kinerja_sub_kegiatan(&conn, tahun_aktif(&conn)?, id, &kinerja, &indikator, &satuan)
}

#[tauri::command]
fn periksa_nomenklatur(file_path: String) -> Result<commands::nomenklatur::HasilImpor, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::nomenklatur::periksa(&conn, tahun_aktif(&conn)?, &file_path)
}

#[tauri::command]
fn impor_nomenklatur(file_path: String, timpa: bool) -> Result<commands::nomenklatur::HasilImpor, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::nomenklatur::impor(&conn, tahun_aktif(&conn)?, &file_path, timpa)
}

#[tauri::command]
fn toggle_master_sub_kegiatan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::toggle_master_sub_kegiatan(&conn, id)
}

#[tauri::command]
fn hapus_master_sub_kegiatan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::hapus_master_sub_kegiatan(&conn, id)
}

// ── Ancer-ancer Pagu ─────────────────────────────────────────────────────────

#[tauri::command(async)]
fn get_ancer_ancer(anggaran_id: i64) -> Result<ancer_ancer::DaftarAncer, String> {
    baca(|conn| ancer_ancer::get(conn, anggaran_id))
}

#[tauri::command]
fn set_pakai_ancer_ancer(anggaran_id: i64, pakai: bool) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::set_pakai(&conn, anggaran_id, pakai)
}

#[tauri::command]
fn baca_tempelan_ancer_ancer(teks: String) -> Result<ancer_ancer::Tempelan, String> {
    ancer_ancer::baca_tempelan(&teks)
}

#[tauri::command]
fn tambah_ancer_ancer(anggaran_id: i64, baris: Vec<ancer_ancer::BarisAncer>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::tambah(&conn, anggaran_id, &baris)
}

#[tauri::command]
fn tempel_ancer_ancer(anggaran_id: i64, baris: Vec<ancer_ancer::BarisAncer>, total: Option<f64>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::tempel(&conn, anggaran_id, &baris, total)
}

#[tauri::command]
fn set_total_ancer_ancer(anggaran_id: i64, total: Option<f64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::set_total(&conn, anggaran_id, total)
}

#[tauri::command]
fn set_sub_ancer_ancer(anggaran_id: i64, master_ids: Vec<i64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::set_sub(&conn, anggaran_id, &master_ids)
}

#[tauri::command]
fn ubah_ancer_ancer(id: i64, baris: ancer_ancer::BarisAncer) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::ubah(&conn, id, &baris)
}

#[tauri::command]
fn hapus_ancer_ancer(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::hapus(&conn, id)
}

#[tauri::command]
fn tandai_ancer_ancer(anggaran_id: i64, item_ids: Vec<i64>, ancer_id: Option<i64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    ancer_ancer::tandai(&conn, anggaran_id, &item_ids, ancer_id)
}

// ── Anggaran Sub Kegiatan ─────────────────────────────────────────────────────

#[tauri::command]
fn get_anggaran_sub_kegiatan(anggaran_id: i64) -> Result<Vec<models::kegiatan::AnggaranSubKegiatan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_anggaran_sub_kegiatan(&conn, anggaran_id)
}

#[tauri::command]
fn tambah_anggaran_sub_kegiatan(input: TambahAnggaranSubKegiatanInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::tambah_anggaran_sub_kegiatan(&conn, input)
}

#[tauri::command]
fn periksa_impor_pagu(anggaran_id: i64, file_path: String) -> Result<commands::impor_pagu::HasilImporPagu, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::impor_pagu::periksa(&conn, anggaran_id, &file_path)
}

#[tauri::command]
fn impor_pagu(anggaran_id: i64, file_path: String, timpa: bool) -> Result<commands::impor_pagu::HasilImporPagu, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::impor_pagu::impor(&conn, anggaran_id, &file_path, timpa)
}

#[tauri::command]
fn periksa_impor_rincian(anggaran_id: i64, file_path: String, timpa: bool) -> Result<commands::impor_rincian::HasilImporRincian, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::impor_rincian::periksa(&conn, anggaran_id, &file_path, timpa)
}

#[tauri::command]
fn impor_rincian(anggaran_id: i64, file_path: String, timpa: bool) -> Result<commands::impor_rincian::HasilImporRincian, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::impor_rincian::impor(&conn, anggaran_id, &file_path, timpa)
}

#[tauri::command]
fn update_anggaran_sub_kegiatan(id: i64, pagu: f64, sumber_dana_id: Option<i64>, lokasi: Option<String>, waktu_pelaksanaan: Option<String>, keluaran: Option<String>, target_keluaran: Option<String>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::update_anggaran_sub_kegiatan(&conn, id, pagu, sumber_dana_id, lokasi, waktu_pelaksanaan, keluaran, target_keluaran)
}

// ─── Bandingkan & Salin ────────────────────────────────────────────────

#[tauri::command]
fn get_rekam(anggaran_id: i64) -> Result<Vec<models::ruang_kerja::Rekam>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rk::get_rekam(&conn, anggaran_id)
}

#[tauri::command(async)]
fn bandingkan(a: commands::bandingkan::Sumber, b: commands::bandingkan::Sumber) -> Result<commands::bandingkan::HasilBandingkan, String> {
    baca(|conn| commands::bandingkan::bandingkan(conn, a, b))
}

#[tauri::command]
fn baca_tempelan_gaji(teks: String) -> Result<commands::tempel_gaji::Tempelan, String> {
    commands::tempel_gaji::baca_tempelan(&teks)
}

#[tauri::command]
fn get_hitungan_gaji(anggaran_id: i64) -> Result<commands::tempel_gaji::HitunganGaji, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tempel_gaji::get_hitungan(&conn, anggaran_id)
}

#[tauri::command]
fn simpan_hitungan_gaji(anggaran_id: i64, isi: serde_json::Value) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tempel_gaji::simpan_hitungan(&conn, anggaran_id, &isi)
}

#[tauri::command]
fn periksa_nominal_gaji(anggaran_sub_kegiatan_id: i64, nominal: Vec<commands::tempel_gaji::NominalGaji>) -> Result<commands::tempel_gaji::HasilGaji, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tempel_gaji::periksa(&conn, anggaran_sub_kegiatan_id, &nominal)
}

#[tauri::command]
fn terapkan_nominal_gaji(anggaran_sub_kegiatan_id: i64, nominal: Vec<commands::tempel_gaji::NominalGaji>) -> Result<commands::tempel_gaji::HasilGaji, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::tempel_gaji::terapkan(&conn, anggaran_sub_kegiatan_id, &nominal)
}

#[tauri::command(async)]
fn get_anggaran_kas(anggaran_id: i64) -> Result<commands::anggaran_kas::AnggaranKas, String> {
    baca(|conn| commands::anggaran_kas::baca(conn, anggaran_id))
}

#[tauri::command]
fn get_banding_kas(anggaran_id: i64) -> Result<commands::banding_kas::Banding, String> {
    baca(|conn| commands::banding_kas::banding(conn, anggaran_id))
}

#[tauri::command]
fn simpan_volume_kas(anggaran_id: i64, item_id: i64, bulan: commands::anggaran_kas::Bulanan) -> Result<commands::anggaran_kas::Baris, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggaran_kas::simpan_item(&conn, anggaran_id, item_id, &bulan)
}

#[tauri::command]
fn bagi_anggaran_kas(anggaran_id: i64, kode_sub: String, kode_rekening: Option<String>, bulan: Vec<usize>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggaran_kas::bagi_rata(&conn, anggaran_id, &kode_sub, kode_rekening.as_deref(), &bulan)
}

#[tauri::command]
fn isi_anggaran_kas_kosong(anggaran_id: i64, gaji: std::collections::HashMap<String, commands::anggaran_kas::Bulanan>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggaran_kas::isi_kosong(&conn, anggaran_id, &gaji)
}

#[tauri::command]
fn sesuaikan_anggaran_kas(anggaran_id: i64, mulai: usize) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggaran_kas::sesuaikan(&conn, anggaran_id, mulai)
}

#[tauri::command]
fn catat_anggaran_kas(anggaran_id: i64, tanggal: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggaran_kas::catat(&conn, anggaran_id, &tanggal)
}

#[tauri::command]
fn export_anggaran_kas(anggaran_id: i64, output_path: String) -> Result<(), String> {
    baca(|conn| commands::anggaran_kas::ekspor(conn, anggaran_id, &output_path))
}

#[tauri::command]
fn export_displan(anggaran_id: i64, bulan: Option<usize>, output_path: String) -> Result<(), String> {
    baca(|conn| commands::ekspor_displan::ekspor(conn, anggaran_id, bulan, &output_path))
}

#[tauri::command]
fn unggah_realisasi(anggaran_id: i64, paths: Vec<String>) -> Result<Vec<usize>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi::unggah(&conn, anggaran_id, &paths)
}

#[tauri::command]
fn hapus_realisasi(anggaran_id: i64, bulan: usize) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi::hapus(&conn, anggaran_id, bulan)
}

#[tauri::command]
fn simpan_kebutuhan_rekening(anggaran_id: i64, kode_sub: String, kode_rekening: String, setahun: Option<f64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi::simpan_kebutuhan(&conn, anggaran_id, &kode_sub, &kode_rekening, setahun)
}

#[tauri::command(async)]
fn get_kredit(anggaran_id: i64) -> Result<commands::realisasi::DaftarKredit, String> {
    baca(|conn| commands::realisasi::daftar(conn, anggaran_id))
}

#[tauri::command(async)]
fn get_realisasi_fisik(anggaran_id: i64, bulan: usize) -> Result<commands::realisasi_fisik::DaftarFisik, String> {
    baca(|conn| commands::realisasi_fisik::daftar(conn, anggaran_id, bulan))
}

#[tauri::command]
fn atur_cara_fisik(anggaran_id: i64, item_id: i64, cara: Option<commands::realisasi_fisik::Cara>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi_fisik::atur_cara(&conn, anggaran_id, item_id, cara)
}

#[tauri::command(async)]
fn ekspor_laporan_realisasi(laporan: commands::laporan_realisasi::Laporan, path: String) -> Result<(), String> {
    commands::laporan_realisasi::tulis(&laporan, &path)
}

#[tauri::command(async)]
fn get_profil_opd() -> Result<commands::profil::IsiProfil, String> {
    baca(commands::profil::isi)
}

#[tauri::command]
fn simpan_profil_opd(profil: commands::profil::Profil) -> Result<commands::profil::Profil, String> {
    let mut conn = db::init_db().map_err(|e| e.to_string())?;
    commands::profil::simpan(&mut conn, &profil)
}

#[tauri::command]
fn simpan_penanda_tangan(penanda: commands::realisasi_fisik::Penanda) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi_fisik::simpan_penanda(&conn, &penanda)
}

#[tauri::command]
fn atur_gabungan_fisik(cara: String) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi_fisik::atur_gabungan(&conn, &cara)
}

#[tauri::command(async)]
fn buat_lembar_fisik(anggaran_id: i64, bulan: usize, folder: String) -> Result<Vec<String>, String> {
    baca(|conn| commands::realisasi_fisik::buat_lembar(conn, anggaran_id, bulan, &folder))
}

#[tauri::command]
fn masukkan_lembar_fisik(anggaran_id: i64, paths: Vec<String>) -> Result<Vec<commands::realisasi_fisik::LembarMasuk>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::realisasi_fisik::masukkan(&conn, anggaran_id, &paths)
}

#[tauri::command(async)]
fn get_bidang(tahun_anggaran_id: Option<i64>) -> Result<commands::bidang::DaftarBidang, String> {
    baca(|conn| commands::bidang::daftar(conn, tahun_anggaran_id))
}

#[tauri::command]
fn simpan_bidang(id: Option<i64>, nama: String) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::bidang::simpan(&conn, id, &nama)
}

#[tauri::command]
fn hapus_bidang(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::bidang::hapus(&conn, id)
}

#[tauri::command]
fn pasang_bidang(kode_sub: Vec<String>, bidang_id: Option<i64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::bidang::pasang(&conn, &kode_sub, bidang_id)
}

#[tauri::command(async)]
fn periksa_ekspor_sipd(anggaran_id: i64, paths: Vec<String>) -> Result<Vec<commands::cocokkan_sipd::PeriksaBerkas>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cocokkan_sipd::periksa(&conn, anggaran_id, &paths)
}

#[tauri::command(async)]
fn simpan_ekspor_sipd(anggaran_id: i64, berkas: Vec<commands::cocokkan_sipd::BerkasInput>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cocokkan_sipd::simpan(&conn, anggaran_id, &berkas)
}

#[tauri::command]
fn hapus_ekspor_sipd(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cocokkan_sipd::hapus(&conn, id)
}

#[tauri::command(async)]
fn cocokkan_sipd(rencana: commands::bandingkan::Sumber, dasar: Option<commands::bandingkan::Sumber>) -> Result<commands::cocokkan_sipd::HasilCocok, String> {
    baca(|conn| commands::cocokkan_sipd::cocokkan(conn, &rencana, dasar.as_ref()))
}

#[tauri::command(async)]
fn ambil_dari_sipd(anggaran_id: i64, unggahan_id: i64, kunci: Vec<String>) -> Result<commands::ambil_sipd::HasilAmbil, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::ambil_sipd::ambil(&conn, anggaran_id, unggahan_id, &kunci)
}

#[tauri::command]
fn centang_sipd(anggaran_id: i64, kunci: String, waktu: Option<String>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::cocokkan_sipd::centang(&conn, anggaran_id, &kunci, waktu.as_deref())
}

#[tauri::command]
fn atur_anggap_sama(anggaran_id: i64, kunci: Vec<String>, sama: bool) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::anggap_sama::atur(&conn, anggaran_id, &kunci, sama)
}

#[tauri::command]
fn export_bandingkan(
    a: commands::bandingkan::Sumber, b: commands::bandingkan::Sumber, hanya_berubah: bool, output_path: String,
) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    let hasil = commands::bandingkan::bandingkan(&conn, a, b)?;
    commands::export::export_bandingkan(&hasil, &commands::jalur::baca(&conn, tahun_aktif(&conn)?)?, hanya_berubah, &output_path)
}

#[tauri::command(async)]
fn ekspor_bahan_rup(a: commands::bandingkan::Sumber, b: commands::bandingkan::Sumber, output_path: String) -> Result<(), String> {
    baca(|conn| commands::bahan_rup::ekspor(conn, a, b, &output_path))
}

#[tauri::command]
fn pratinjau_salin(sumber: commands::bandingkan::Sumber, anggaran_tujuan_id: i64) -> Result<commands::salin::Pratinjau, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::salin::pratinjau(&conn, sumber, anggaran_tujuan_id)
}

#[tauri::command]
fn salin_anggaran(opsi: commands::salin::OpsiSalin) -> Result<commands::salin::HasilSalin, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::salin::salin(&conn, opsi)
}

#[tauri::command]
fn get_nama_jalur() -> Result<commands::jalur::NamaJalur, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    commands::jalur::baca(&conn, tahun_aktif(&conn)?)
}

#[tauri::command]
fn get_ringkasan_sub_kegiatan(anggaran_id: i64) -> Result<Vec<keg::RingkasanSub>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::get_ringkasan_sub_kegiatan(&conn, anggaran_id)
}

#[tauri::command]
fn hapus_anggaran_sub_kegiatan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    keg::hapus_anggaran_sub_kegiatan(&conn, id)
}

#[tauri::command]
fn toggle_bebas_shs(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE anggaran_sub_kegiatan SET bebas_shs = CASE WHEN bebas_shs = 1 THEN 0 ELSE 1 END WHERE id = ?1",
        rusqlite::params![id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

// ── Sumber Dana & Rincian ────────────────────────────────────────────────────

#[tauri::command]
fn get_sumber_dana(tahun_anggaran_id: i64) -> Result<Vec<models::rincian::SumberDana>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_sumber_dana(&conn, tahun_anggaran_id)
}

#[tauri::command]
fn tambah_sumber_dana(input: TambahSumberDanaInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::tambah_sumber_dana(&conn, input)
}

#[tauri::command(async)]
fn get_rincian_sub(anggaran_sub_kegiatan_id: i64) -> Result<models::rincian::RincianSub, String> {
    baca(|conn| rin::get_rincian_sub(conn, anggaran_sub_kegiatan_id))
}

#[tauri::command]
fn get_rincian_rekening(anggaran_sub_kegiatan_id: i64) -> Result<Vec<models::rincian::RincianRekening>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_rincian_rekening(&conn, anggaran_sub_kegiatan_id)
}

#[tauri::command]
fn tambah_rincian_rekening(input: TambahRincianRekeningInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::tambah_rincian_rekening(&conn, input)
}

#[tauri::command]
fn get_rincian_pengelompokan(rincian_rekening_id: i64) -> Result<Vec<models::rincian::RincianPengelompokan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_rincian_pengelompokan(&conn, rincian_rekening_id)
}

#[tauri::command]
fn tambah_rincian_pengelompokan(input: TambahRincianPengelompokanInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::tambah_rincian_pengelompokan(&conn, input)
}

#[tauri::command]
fn ubah_rincian_pengelompokan(id: i64, label: String, jenis: String, sumber_dana_id: Option<i64>) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::ubah_rincian_pengelompokan(&conn, id, &label, &jenis, sumber_dana_id)
}

#[tauri::command]
fn get_rincian_keterangan(rincian_pengelompokan_id: i64) -> Result<Vec<models::rincian::RincianKeterangan>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_rincian_keterangan(&conn, rincian_pengelompokan_id)
}

#[tauri::command]
fn tambah_rincian_keterangan(input: TambahRincianKeteranganInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::tambah_rincian_keterangan(&conn, input)
}

#[tauri::command]
fn get_rincian_item(rincian_keterangan_id: i64) -> Result<Vec<models::rincian::RincianItem>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_rincian_item(&conn, rincian_keterangan_id)
}

#[tauri::command]
fn tambah_rincian_item(input: TambahRincianItemInput) -> Result<i64, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::tambah_rincian_item(&conn, input)
}

#[tauri::command]
fn hapus_rincian_rekening(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::hapus_rincian_rekening(&conn, id)
}

#[tauri::command]
fn hapus_rincian_pengelompokan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::hapus_rincian_pengelompokan(&conn, id)
}

#[tauri::command]
fn hapus_rincian_keterangan(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::hapus_rincian_keterangan(&conn, id)
}

#[tauri::command]
fn update_rincian_item(id: i64, shs_id: Option<i64>, uraian: String, spesifikasi: Option<String>, volume: f64, satuan: String, koef2: Option<f64>, satuan2: Option<String>, koef3: Option<f64>, satuan3: Option<String>, koef4: Option<f64>, satuan4: Option<String>, harga: f64, ppn: f64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::update_rincian_item(&conn, id, shs_id, &uraian, spesifikasi.as_deref(), volume, &satuan, koef2, satuan2.as_deref(), koef3, satuan3.as_deref(), koef4, satuan4.as_deref(), harga, ppn)
}

#[tauri::command]
fn hapus_rincian_item(id: i64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::hapus_rincian_item(&conn, id)
}

#[tauri::command]
fn get_realisasi_summary(anggaran_id: i64) -> Result<Vec<(i64, f64, f64)>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare("
        SELECT ask.id,
            COALESCE(SUM(ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + CASE WHEN ri.ppn > 0 THEN 0.11 ELSE 0.0 END)), 0.0),
            COALESCE(SUM(ri.realisasi), 0.0)
        FROM anggaran_sub_kegiatan ask
        LEFT JOIN rincian_rekening rrek ON rrek.anggaran_sub_kegiatan_id = ask.id
        LEFT JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rrek.id
        LEFT JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
        LEFT JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
        WHERE ask.anggaran_id = ?1
        GROUP BY ask.id
    ").map_err(|e| e.to_string())?;
    let rows = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok((row.get::<_,i64>(0)?, row.get::<_,f64>(1)?, row.get::<_,f64>(2)?))
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok()).collect();
    Ok(rows)
}

#[tauri::command]
fn update_realisasi_item(id: i64, realisasi: f64) -> Result<(), String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::update_realisasi(&conn, id, realisasi)
}

#[tauri::command]
fn cek_status_rincian(anggaran_id: i64) -> Result<Vec<(i64, bool)>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::cek_status_rincian(&conn, anggaran_id)
}

#[tauri::command]
fn get_shs_rencana_dipakai(anggaran_id: i64) -> Result<Vec<(i64, String, String, String, f64)>, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::get_shs_rencana_dipakai(&conn, anggaran_id)
}

#[tauri::command]
fn terapkan_pemetaan_shs(anggaran_id: i64, pemetaan: Vec<(i64, i64)>) -> Result<usize, String> {
    let conn = db::init_db().map_err(|e| e.to_string())?;
    rin::terapkan_pemetaan_shs(&conn, anggaran_id, pemetaan)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    db::init_db().expect("Gagal inisialisasi database");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            // Anggaran
            get_anggaran,
            update_tahap_anggaran,
            update_catatan_anggaran,
            get_dashboard_summary,
            // Surat Edaran
            get_surat_edaran,
            buat_surat_edaran,
            hapus_surat_edaran,
            // Penetapan
            get_penetapan,
            tetapkan,
            perbaiki_dasar_hukum,
            bandingkan_penetapan,
            periksa_pergeseran,
            // Rekam & Uji Coba
            get_ruang_kerja,
            get_uji_coba_aktif,
            rekam,
            pulihkan_rekam,
            hapus_rekam,
            buat_uji_coba,
            pindah_uji_coba,
            ubah_nama_uji_coba,
            get_perubahan_uji_coba,
            terapkan_uji_coba,
            buang_uji_coba,
            // SHS
            import_shs,
            get_shs_rekening,
            search_shs,
            get_kode_barang,
            tambah_kode_barang,
            hapus_kode_barang,
            get_ringkasan_shs,
            get_halaman_shs,
            tambah_shs,
            hapus_shs,
            get_selisih_harga_shs,
            terapkan_harga_shs,
            // Export
            export_shs_rencana,
            export_shs_resmi,
            export_kertas_kerja,
            // Cadangan Data
            get_info_cadangan,
            get_cadangan_terakhir,
            cadangkan_data,
            atur_cadangan_otomatis,
            jalankan_cadangan_otomatis,
            periksa_cadangan,
            pulihkan_data,
            // Usulan SHS
            get_daftar_kelompok_aset,
            get_usulan_shs,
            buat_usulan_shs,
            impor_usulan_shs,
            simpan_usulan_shs,
            get_harga_resmi,
            pilih_shs_terbit,
            hapus_usulan_shs,
            get_calon_usulan_shs,
            get_kode_shs_terbit,
            get_saran_kelompok_aset,
            export_usulan_shs,
            // Tahun Anggaran
            get_tahun_anggaran,
            tambah_tahun_anggaran,
            set_tahun_anggaran_aktif,
            hapus_tahun_anggaran,
            // Rekening
            get_semua_rekening,
            import_rekening_bulk,
            periksa_referensi_sipd,
            impor_referensi_sipd,
            get_daftar_satuan,
            get_nama_rekening,
            get_pohon_kode,
            get_rinci_kode,
            cari_shs_kode,
            hapus_rekening,
            update_rekening_uraian,
            cari_rekening,
            cari_atau_buat_rekening,
            // Master
            get_master_program,
            tambah_master_program,
            toggle_master_program,
            hapus_master_program,
            get_master_kegiatan,
            tambah_master_kegiatan,
            toggle_master_kegiatan,
            hapus_master_kegiatan,
            get_master_sub_kegiatan,
            get_master_sub_kegiatan_aktif,
            tambah_master_sub_kegiatan,
            toggle_master_sub_kegiatan,
            update_kinerja_sub_kegiatan,
            periksa_nomenklatur,
            impor_nomenklatur,
            hapus_master_sub_kegiatan,
            // Ancer-ancer Pagu
            get_ancer_ancer,
            set_pakai_ancer_ancer,
            baca_tempelan_ancer_ancer,
            tambah_ancer_ancer,
            tempel_ancer_ancer,
            set_total_ancer_ancer,
            set_sub_ancer_ancer,
            ubah_ancer_ancer,
            hapus_ancer_ancer,
            tandai_ancer_ancer,
            // Prakiraan Maju
            get_prakiraan_maju,
            simpan_persen_prakiraan,
            simpan_nilai_prakiraan,
            baca_tempelan_prakiraan,
            export_prakiraan_maju,
            // Anggaran Sub Kegiatan
            get_anggaran_sub_kegiatan,
            tambah_anggaran_sub_kegiatan,
            update_anggaran_sub_kegiatan,
            periksa_impor_pagu,
            impor_pagu,
            periksa_impor_rincian,
            impor_rincian,
            hapus_anggaran_sub_kegiatan,
            get_rekam,
            bandingkan,
            export_bandingkan,
            ekspor_bahan_rup,
            baca_tempelan_gaji,
            get_hitungan_gaji,
            simpan_hitungan_gaji,
            get_anggaran_kas,
            get_banding_kas,
            simpan_volume_kas,
            bagi_anggaran_kas,
            isi_anggaran_kas_kosong,
            sesuaikan_anggaran_kas,
            catat_anggaran_kas,
            export_anggaran_kas,
            export_displan,
            periksa_nominal_gaji,
            terapkan_nominal_gaji,
            unggah_realisasi,
            hapus_realisasi,
            simpan_kebutuhan_rekening,
            get_kredit,
            get_realisasi_fisik,
            atur_cara_fisik,
            atur_gabungan_fisik,
            get_profil_opd,
            simpan_profil_opd,
            simpan_penanda_tangan,
            ekspor_laporan_realisasi,
            buat_lembar_fisik,
            masukkan_lembar_fisik,
            get_bidang,
            simpan_bidang,
            hapus_bidang,
            pasang_bidang,
            periksa_ekspor_sipd,
            simpan_ekspor_sipd,
            hapus_ekspor_sipd,
            cocokkan_sipd,
            ambil_dari_sipd,
            centang_sipd,
            atur_anggap_sama,
            pratinjau_salin,
            salin_anggaran,
            get_nama_jalur,
            get_ringkasan_sub_kegiatan,
            toggle_bebas_shs,
            // Sumber Dana
            get_sumber_dana,
            tambah_sumber_dana,
            // Rincian
            get_rincian_sub,
            get_rincian_rekening,
            tambah_rincian_rekening,
            get_rincian_pengelompokan,
            tambah_rincian_pengelompokan,
            ubah_rincian_pengelompokan,
            get_rincian_keterangan,
            tambah_rincian_keterangan,
            get_rincian_item,
            tambah_rincian_item,
            hapus_rincian_rekening,
            hapus_rincian_pengelompokan,
            hapus_rincian_keterangan,
            update_rincian_item,
            hapus_rincian_item,
            get_realisasi_summary,
            update_realisasi_item,
            cek_status_rincian,
            get_shs_rencana_dipakai,
            terapkan_pemetaan_shs,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application")
}
