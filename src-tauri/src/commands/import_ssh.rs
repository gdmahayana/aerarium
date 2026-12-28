use calamine::{open_workbook, Data, DataType, Reader, Xlsx};
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashSet;
use serde::{Deserialize, Serialize};

use super::impor_pagu::baca_rupiah;
use super::rekening::Kamus;
use super::tautan_shs;

#[derive(Debug, Serialize, Deserialize)]
pub struct ShsItem {
    pub id: i64,
    pub jenis: String,
    pub sumber: String,
    pub kode: String,
    pub kode_kelompok: Option<String>,
    pub uraian_kelompok: Option<String>,
    pub id_sipd: Option<String>,
    pub uraian: String,
    pub spesifikasi: Option<String>,
    pub satuan: String,
    pub harga: f64,
    pub kode_rekening: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportResult {
    pub inserted: usize,
    pub updated: usize,
    pub skipped: usize,
    pub kode_barang_inserted: usize,
    pub rekening_inserted: usize,
    /// Item rincian yang baru terhubung ke SHS
    pub item_tertaut: usize,
    /// Baris dari impor lama yang kolomnya bergeser, dibuang karena isinya sudah diganti
    pub rusak_dibersihkan: usize,
    /// SHS resmi sejenis dari impor sebelumnya yang tidak ada di file ini. Tidak dihapus
    /// tanpa ditanya.
    pub tidak_di_file: Vec<i64>,
    /// Tahun yang tertulis di judul file
    pub tahun_file: Option<i64>,
    /// Hasil usulan SHS yang sudah diajukan, menurut SHS resmi setelah impor ini
    pub usulan: super::usulan_shs::RingkasUsulan,
}

/// Kode bertingkat seperti `8.1.02.02.01.0006.00005`.
fn seperti_kode(s: &str) -> bool {
    s.contains('.') && s.split('.').all(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()))
}

fn sel(row: &[Data], i: usize) -> String {
    match row.get(i) {
        // ID dan kode yang tersimpan sebagai angka tidak boleh menjadi "4548378.0"
        Some(c) => c.get_float().filter(|f| f.fract() == 0.0).map(|f| (f as i64).to_string())
            .unwrap_or_else(|| c.to_string().trim().to_string()),
        None => String::new(),
    }
}

fn baca_harga(row: &[Data], i: usize) -> Option<f64> {
    baca_nominal(row.get(i)?)
}

pub(super) fn baca_nominal(c: &Data) -> Option<f64> {
    if let Some(n) = c.get_float().or_else(|| c.get_int().map(|n| n as f64)) {
        return Some(n);
    }
    let teks = c.to_string();
    let teks = teks.trim();
    // "32,851,000.00": titik diikuti dua angka di akhir hanya mungkin desimal
    match teks.rsplit_once('.') {
        Some((bulat, sen)) if sen.len() == 2 => format!("{}.{sen}", bulat.replace(',', "")).parse().ok(),
        _ => baca_rupiah(teks),
    }
}

/// Letak tiap kolom di file.
struct Kolom {
    kode_kelompok: Option<usize>,
    uraian_kelompok: Option<usize>,
    id_sipd: Option<usize>,
    kode: usize,
    uraian: usize,
    spesifikasi: Option<usize>,
    satuan: usize,
    harga: usize,
    rekening: Option<usize>,
}

/// Susunan ekspor SIPD sebelum 2027, dipakai bila judul kolomnya tidak dikenali.
const KOLOM_LAMA: Kolom = Kolom {
    kode_kelompok: Some(0), uraian_kelompok: Some(1), id_sipd: Some(2), kode: 3, uraian: 4,
    spesifikasi: Some(5), satuan: 6, harga: 7, rekening: Some(8),
};

/// Kolom menurut judulnya, atau nama judul wajib yang tidak ada.
fn baca_judul_kolom(row: &[Data]) -> Result<Kolom, Vec<&'static str>> {
    let judul: Vec<String> = row
        .iter()
        .map(|c| c.to_string().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect())
        .collect();
    let cari = |nama: &[&str]| judul.iter().position(|j| nama.contains(&j.as_str()));
    let wajib = [
        ("Kode", cari(&["kode", "kodebarang", "kodestandarharga"])),
        ("Uraian", cari(&["uraian", "uraianbarang", "uraianstandarharga"])),
        ("Satuan", cari(&["satuan"])),
        ("Harga Satuan", cari(&["harga", "hargarp", "hargasatuan", "hargasatuanrp"])),
    ];
    let [(_, Some(kode)), (_, Some(uraian)), (_, Some(satuan)), (_, Some(harga))] = wajib else {
        return Err(wajib.iter().filter(|w| w.1.is_none()).map(|w| w.0).collect());
    };
    Ok(Kolom {
        kode_kelompok: cari(&["kodekelompok", "kodekelompokbarang"]),
        uraian_kelompok: cari(&["uraiankelompok", "uraiankelompokbarang"]),
        id_sipd: cari(&["idstandarharga", "idsipd", "id"]),
        kode, uraian, satuan, harga,
        spesifikasi: cari(&["spesifikasi"]),
        rekening: cari(&["koderekening", "rekening"]),
    })
}

/// Baris isi pertama dan letak kolomnya. File yang tidak dikenali ditolak supaya isinya
/// tidak tersimpan di kolom yang salah.
fn cari_kolom(baris: &[&[Data]]) -> Result<(usize, Kolom), String> {
    let mut kurang: Option<Vec<&str>> = None;
    for (i, row) in baris.iter().take(20).enumerate() {
        match baca_judul_kolom(row) {
            Ok(kolom) => return Ok((i + 1, kolom)),
            Err(k) if k.len() <= 2 => { kurang.get_or_insert(k); }
            Err(_) => {}
        }
    }
    let ada_huruf = |s: String| s.chars().any(char::is_alphabetic);
    let isi = baris.get(1..).unwrap_or_default();
    let cocok = isi
        .iter()
        .filter(|r| {
            seperti_kode(&sel(r, KOLOM_LAMA.kode)) && ada_huruf(sel(r, KOLOM_LAMA.uraian))
                && ada_huruf(sel(r, KOLOM_LAMA.satuan)) && baca_harga(r, KOLOM_LAMA.harga).is_some()
        })
        .count();
    if kurang.is_none() && cocok > 0 && cocok * 2 >= isi.len() {
        return Ok((1, KOLOM_LAMA));
    }
    let kurang = kurang.unwrap_or_else(|| vec!["Kode", "Uraian", "Satuan", "Harga Satuan"]);
    Err(format!("Tidak ada yang diimpor: judul kolom {} tidak ditemukan di file ini.", kurang.join(", ")))
}

#[derive(Default)]
struct Judul {
    jenis: Option<&'static str>,
    tahun: Option<i64>,
}

/// Judul di atas tabel, mis. "Standar Biaya Umum (SBU)" dan "Tahun Anggaran 2027".
fn baca_judul(baris: &[&[Data]]) -> Judul {
    let mut judul = Judul::default();
    for teks in baris.iter().flat_map(|r| r.iter()).map(|c| c.to_string()) {
        for jenis in ["SSH", "SBU", "HSPK", "ASB"] {
            if teks.contains(&format!("({jenis})")) {
                judul.jenis = Some(jenis);
            }
        }
        if let Some(tahun) = teks.trim().strip_prefix("Tahun Anggaran").and_then(|t| t.trim().parse().ok()) {
            judul.tahun = Some(tahun);
        }
    }
    judul
}

/// Impor lama membaca format SIPD 2027 bergeser satu kolom: uraiannya berisi kode,
/// harganya 0, dan harga aslinya masuk sebagai kode rekening. Satuan dan rekeningnya tidak tersimpan,
/// jadi hanya bisa diganti dengan impor ulang.
fn bersihkan_bergeser(conn: &Connection, tahun_id: i64, jenis: &str) -> rusqlite::Result<usize> {
    let calon: Vec<(i64, String)> = conn
        .prepare("SELECT id, uraian FROM shs WHERE tahun_anggaran_id = ?1 AND jenis = ?2 AND sumber = 'resmi' AND harga = 0")?
        .query_map(rusqlite::params![tahun_id, jenis], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (id, _) in calon.iter().filter(|(_, uraian)| seperti_kode(uraian) || uraian == "Kode") {
        conn.execute("UPDATE rincian_item SET shs_id = NULL WHERE shs_id = ?1", [id])?;
        n += conn.execute("DELETE FROM shs WHERE id = ?1", [id])?;
    }
    if n > 0 {
        super::rekening::bersihkan_bukan_kode(conn)?;
        let kelompok: Vec<(i64, String)> = conn
            .prepare("SELECT id, uraian FROM kode_barang")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, _) in kelompok.iter().filter(|(_, uraian)| seperti_kode(uraian) || uraian == "Kode Kelompok") {
            conn.execute("DELETE FROM kode_barang WHERE id = ?1", [id])?;
        }
    }
    Ok(n)
}

pub fn import_shs_from_excel(
    conn: &Connection,
    file_path: &str,
    tahun_anggaran_id: i64,
    jenis: &str,
) -> Result<ImportResult, String> {
    let mut workbook: Xlsx<_> =
        open_workbook(file_path).map_err(|e| format!("Gagal buka file: {}", e))?;

    let sheet_names = workbook.sheet_names().to_vec();
    let sheet_name = sheet_names
        .first()
        .ok_or("File Excel tidak memiliki sheet")?
        .clone();

    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|e| format!("Gagal baca sheet: {}", e))?;

    let baris: Vec<&[Data]> =
        range.rows().filter(|r| r.iter().any(|c| !c.to_string().trim().is_empty())).collect();
    let (awal, kolom) = cari_kolom(&baris)?;
    let judul = baca_judul(&baris[..awal]);
    if let Some(j) = judul.jenis.filter(|j| *j != jenis) {
        return Err(format!("Tidak ada yang diimpor: file ini berisi {j}, tetapi jenis yang dipilih {jenis}."));
    }

    // Satu transaksi: file yang gagal di tengah tidak meninggalkan SHS setengah jadi
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let conn: &Connection = &tx;

    let mut result = ImportResult {
        inserted: 0,
        updated: 0,
        skipped: 0,
        kode_barang_inserted: 0,
        rekening_inserted: 0,
        item_tertaut: 0,
        rusak_dibersihkan: 0,
        tidak_di_file: Vec::new(),
        usulan: Default::default(),
        tahun_file: judul.tahun,
    };

    result.rusak_dibersihkan =
        bersihkan_bergeser(conn, tahun_anggaran_id, jenis).map_err(|e| e.to_string())?;

    let mut di_file: HashSet<i64> = HashSet::new();
    for row in &baris[awal..] {
        let isian = |i: Option<usize>| i.map(|i| sel(row, i)).filter(|s| !s.is_empty());
        let (kode, uraian, satuan) = (sel(row, kolom.kode), sel(row, kolom.uraian), sel(row, kolom.satuan));
        let (kode_kelompok, uraian_kelompok) = (isian(kolom.kode_kelompok), isian(kolom.uraian_kelompok));
        let (id_sipd, spesifikasi) = (isian(kolom.id_sipd), isian(kolom.spesifikasi));
        // Satu sel bisa memuat beberapa kode, dipisah koma atau baris baru
        let rekening: Vec<String> = isian(kolom.rekening)
            .map(|s| s.split([',', ';', '\n', '\r']).map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect())
            .unwrap_or_default();

        // Harga yang tidak terbaca tidak disimpan sebagai Rp0
        let Some(harga) = baca_harga(row, kolom.harga).filter(|_| !kode.is_empty() && !uraian.is_empty()) else {
            result.skipped += 1;
            continue;
        };

        // 1. Upsert kode_barang dari kode_kelompok
        if let (Some(kk), Some(uk)) = (&kode_kelompok, &uraian_kelompok) {
            let affected = conn.execute(
                "INSERT INTO kode_barang (kode, uraian) VALUES (?1, ?2)
                 ON CONFLICT(kode) DO UPDATE SET uraian = excluded.uraian",
                rusqlite::params![kk, uk],
            ).map_err(|e| format!("Gagal simpan kode_barang: {}", e))?;
            if affected > 0 {
                result.kode_barang_inserted += 1;
            }
        }

        // Rekening utama = yang pertama dalam list
        let kode_rekening_utama = rekening.first();

        // 2. Upsert shs. SHS yang sama dikenali dari id_sipd; tanpa id_sipd, dari kode dan
        // isinya, supaya impor ulang memperbarui harga dan bukan menggandakan.
        let ada: Option<i64> = match &id_sipd {
            Some(sid) => conn.query_row(
                "SELECT id FROM shs WHERE id_sipd = ?1 AND tahun_anggaran_id = ?2",
                rusqlite::params![sid, tahun_anggaran_id],
                |row| row.get(0),
            ),
            None => conn.query_row(
                "SELECT id FROM shs WHERE tahun_anggaran_id = ?1 AND kode = ?2 AND sumber = 'resmi' AND jenis = ?3
                    AND id_sipd IS NULL AND uraian = ?4 AND spesifikasi IS ?5 AND satuan = ?6
                 ORDER BY id LIMIT 1",
                rusqlite::params![tahun_anggaran_id, kode, jenis, uraian, spesifikasi, satuan],
                |row| row.get(0),
            ),
        }.optional().map_err(|e| format!("Gagal mencari shs: {}", e))?;
        let shs_id: i64 = if let Some(id) = ada {
            conn.execute(
                "UPDATE shs SET kode=?1, kode_kelompok=?2, uraian_kelompok=?3,
                  uraian=?4, spesifikasi=?5, satuan=?6, harga=?7, kode_rekening=?8
                  WHERE id=?9",
                rusqlite::params![kode, kode_kelompok, uraian_kelompok, uraian,
                    spesifikasi, satuan, harga, kode_rekening_utama, id],
            ).map_err(|e| format!("Gagal update shs: {}", e))?;
            result.updated += 1;
            // Hapus rekening lama sebelum insert baru
            conn.execute("DELETE FROM shs_rekening WHERE shs_id = ?1", rusqlite::params![id])
                .map_err(|e| format!("Gagal update shs_rekening: {}", e))?;
            id
        } else {
            conn.execute(
                "INSERT INTO shs (tahun_anggaran_id, jenis, sumber, kode, kode_kelompok,
                  uraian_kelompok, id_sipd, uraian, spesifikasi, satuan, harga, kode_rekening)
                  VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                rusqlite::params![tahun_anggaran_id, jenis, "resmi", kode, kode_kelompok,
                    uraian_kelompok, id_sipd, uraian, spesifikasi, satuan, harga, kode_rekening_utama],
            ).map_err(|e| format!("Gagal insert shs: {}", e))?;
            result.inserted += 1;
            conn.last_insert_rowid()
        };

        // 3. Insert semua kode_rekening ke shs_rekening
        for kr in &rekening {
            conn.execute(
                "INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (?1, ?2)",
                rusqlite::params![shs_id, kr],
            ).map_err(|e| format!("Gagal insert shs_rekening: {}", e))?;
            result.rekening_inserted += 1;
        }
        di_file.insert(shs_id);
    }

    // SHS yang diinput manual tidak punya id_sipd, jadi tidak dianggap tertinggal
    result.tidak_di_file = conn
        .prepare("SELECT id FROM shs WHERE tahun_anggaran_id = ?1 AND jenis = ?2 AND sumber = 'resmi' AND id_sipd IS NOT NULL")
        .and_then(|mut s| s.query_map(rusqlite::params![tahun_anggaran_id, jenis], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>())
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|id| !di_file.contains(id))
        .collect();

    // 4. Populate tabel rekening dari shs_rekening yang baru diinsert
    populate_rekening_dari_shs(conn)?;

    // 5. Hubungkan item rincian yang sudah ada
    result.item_tertaut = tautan_shs::cocokkan_tahun(conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(result)
}

fn populate_rekening_dari_shs(conn: &rusqlite::Connection) -> Result<(), String> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT kode_rekening FROM shs_rekening WHERE kode_rekening IS NOT NULL AND kode_rekening != ''"
    ).map_err(|e| e.to_string())?;
    let kode_list: Vec<String> = stmt.query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    // SHS jenis lain yang masih bergeser menyimpan harga di kolom rekeningnya
    for kode in kode_list.iter().filter(|k| super::rekening::kode_sah(k)) {
        let segmen: Vec<&str> = kode.split('.').collect();
        for i in 1..=segmen.len() {
            let kode_parent = segmen[..i].join(".");
            super::rekening::simpan(conn, &kode_parent, "").map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn tambah_shs_manual(conn: &Connection, tahun_anggaran_id: i64, jenis: &str, sumber: &str, kode: &str, uraian: &str, spesifikasi: Option<&str>, satuan: &str, harga: f64, kode_rekening: Option<&str>) -> Result<i64, String> {
    // Rekening utama = yang pertama
    let kode_rek_utama = kode_rekening.map(|s| s.split(',').next().unwrap_or("").trim().to_string()).filter(|s| !s.is_empty());
    conn.execute(
        "INSERT INTO shs (tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rekening) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rek_utama],
    ).map_err(|e| e.to_string())?;
    let shs_id = conn.last_insert_rowid();
    // Insert semua kode rekening ke shs_rekening
    if let Some(rek_str) = kode_rekening {
        for kr in rek_str.split(',') {
            let kr = kr.trim();
            if kr.is_empty() { continue; }
            conn.execute(
                "INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (?1, ?2)",
                rusqlite::params![shs_id, kr],
            ).map_err(|e| e.to_string())?;
        }
    }
    tautan_shs::cocokkan_tahun(conn, tahun_anggaran_id).map_err(|e| e.to_string())?;
    Ok(shs_id)
}

/// Satu halaman Database SHS.
#[derive(Debug, Serialize)]
pub struct HalamanShs {
    pub baris: Vec<ShsItem>,
    /// Jumlah SHS yang cocok di semua halaman
    pub total: i64,
}

#[derive(Debug, Serialize)]
pub struct JumlahShs {
    pub sumber: String,
    pub jenis: String,
    pub jumlah: i64,
}

#[derive(Debug, Serialize)]
pub struct RingkasanShs {
    pub jumlah: Vec<JumlahShs>,
    /// Jenis yang diimpor saat kolomnya masih bergeser: uraian berisi kode dan harganya 0
    pub jenis_bergeser: Vec<String>,
}

pub fn ringkasan_shs(conn: &Connection, tahun_id: i64) -> rusqlite::Result<RingkasanShs> {
    let jumlah = conn
        .prepare(
            "SELECT sumber, jenis, COUNT(*) FROM shs WHERE tahun_anggaran_id = ?1
             GROUP BY sumber, jenis ORDER BY sumber, jenis",
        )?
        .query_map([tahun_id], |r| Ok(JumlahShs { sumber: r.get(0)?, jenis: r.get(1)?, jumlah: r.get(2)? }))?
        .collect::<rusqlite::Result<_>>()?;
    let mut jenis_bergeser = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT jenis, uraian FROM shs WHERE tahun_anggaran_id = ?1 AND harga = 0 AND sumber = 'resmi' ORDER BY jenis",
    )?;
    let mut baris = stmt.query([tahun_id])?;
    while let Some(r) = baris.next()? {
        let jenis: String = r.get(0)?;
        if !jenis_bergeser.contains(&jenis) && seperti_kode(&r.get::<_, String>(1)?) {
            jenis_bergeser.push(jenis);
        }
    }
    Ok(RingkasanShs { jumlah, jenis_bergeser })
}

/// SHS dari satu sumber, urut jenis lalu kode. `cari` dicocokkan dengan uraian, kode, kode
/// rekening, dan nama rekening; `jenis` kosong berarti semua jenis. Halaman mulai dari 1.
pub fn halaman_shs(
    conn: &Connection, tahun_id: i64, sumber: &str, jenis: &str, cari: &str, halaman: i64, per_halaman: i64,
) -> rusqlite::Result<HalamanShs> {
    let cari = cari.to_lowercase();
    let (mut rekening, mut rekening_lama) = (Vec::new(), Vec::new());
    if !cari.is_empty() {
        let kamus = Kamus::muat(conn, super::nama_tahun::dari_tahun_id(conn, tahun_id)?)?;
        let cocok = |kode: &str| {
            kode.split(',').map(str::trim).filter(|k| !k.is_empty()).any(|k| {
                k.contains(&cari) || kamus.nama(k).is_some_and(|n| n.to_lowercase().contains(&cari))
            })
        };
        let kode_cocok = |sql: &str| -> rusqlite::Result<Vec<String>> {
            let semua: Vec<String> =
                conn.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(semua.into_iter().filter(|k| cocok(k)).collect())
        };
        rekening = kode_cocok("SELECT DISTINCT kode_rekening FROM shs_rekening")?;
        // Kolom lama, hanya berlaku untuk SHS yang tidak punya baris di shs_rekening
        rekening_lama = kode_cocok("SELECT DISTINCT kode_rekening FROM shs WHERE kode_rekening IS NOT NULL")?;
    }
    let (rekening, rekening_lama) =
        (serde_json::json!(rekening).to_string(), serde_json::json!(rekening_lama).to_string());
    let syarat = "s.tahun_anggaran_id = ?1 AND s.sumber = ?2 AND (?3 = '' OR s.jenis = ?3)
        AND (?4 = '' OR INSTR(LOWER(s.uraian), ?4) OR INSTR(LOWER(s.kode), ?4)
            OR s.id IN (SELECT shs_id FROM shs_rekening WHERE kode_rekening IN (SELECT value FROM json_each(?5)))
            OR (s.kode_rekening IN (SELECT value FROM json_each(?6))
                AND NOT EXISTS (SELECT 1 FROM shs_rekening sr WHERE sr.shs_id = s.id)))";
    let total = conn.query_row(
        &format!("SELECT COUNT(*) FROM shs s WHERE {syarat}"),
        rusqlite::params![tahun_id, sumber, jenis, cari, rekening, rekening_lama],
        |r| r.get(0),
    )?;
    let baris = conn
        .prepare(&format!(
            "SELECT s.id, s.jenis, s.sumber, s.kode, s.kode_kelompok, s.uraian_kelompok, s.id_sipd, s.uraian,
                    s.spesifikasi, s.satuan, s.harga,
                    COALESCE((SELECT GROUP_CONCAT(sr.kode_rekening, ', ') FROM shs_rekening sr WHERE sr.shs_id = s.id),
                             s.kode_rekening)
             FROM shs s WHERE {syarat} ORDER BY s.jenis, s.kode, s.id LIMIT ?7 OFFSET ?8"
        ))?
        .query_map(
            rusqlite::params![
                tahun_id, sumber, jenis, cari, rekening, rekening_lama, per_halaman, (halaman.max(1) - 1) * per_halaman
            ],
            |r| {
                Ok(ShsItem {
                    id: r.get(0)?,
                    jenis: r.get(1)?,
                    sumber: r.get(2)?,
                    kode: r.get(3)?,
                    kode_kelompok: r.get(4)?,
                    uraian_kelompok: r.get(5)?,
                    id_sipd: r.get(6)?,
                    uraian: r.get(7)?,
                    spesifikasi: r.get(8)?,
                    satuan: r.get(9)?,
                    harga: r.get(10)?,
                    kode_rekening: r.get(11)?,
                })
            },
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(HalamanShs { baris, total })
}

pub fn get_kode_barang(conn: &Connection) -> Result<Vec<(i64, String, String)>, String> {
    let mut stmt = conn
        .prepare("SELECT id, kode, uraian FROM kode_barang ORDER BY kode")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

/// Cari SHS yang memuat semua kata di `query`; kalau tidak ada, yang memuat sedikitnya
/// separuhnya. `sumber` "semua" mencari di SHS resmi dan rencana. SHS untuk
/// `kode_rekening` tampil lebih dulu.
pub fn search_shs(
    conn: &Connection, tahun_anggaran_id: i64, query: &str, sumber: &str, kode_rekening: Option<&str>, limit: i64,
) -> Result<Vec<ShsItem>, String> {
    let query = query.to_lowercase();
    let kata: Vec<String> = query.split_whitespace().take(12).map(|k| format!("%{k}%")).collect();
    if kata.is_empty() {
        return Ok(Vec::new());
    }
    let skor = (0..kata.len()).map(|i| format!("(teks LIKE ?{})", i + 7)).collect::<Vec<_>>().join(" + ");
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM (
            SELECT *, {skor} AS skor FROM (
                SELECT s.id, s.jenis, s.sumber, s.kode, s.kode_kelompok, s.uraian_kelompok, s.id_sipd, s.uraian,
                    s.spesifikasi, s.satuan, s.harga, s.kode_rekening,
                    LOWER(s.uraian || ' ' || s.kode || ' ' || COALESCE(s.spesifikasi, '')) AS teks
                FROM shs s WHERE s.tahun_anggaran_id = ?1 AND (?2 = 'semua' OR s.sumber = ?2)
            )
         ) c
         WHERE skor >= ?3
         ORDER BY skor DESC,
            (c.kode_rekening = ?4 OR EXISTS (SELECT 1 FROM shs_rekening sr WHERE sr.shs_id = c.id AND sr.kode_rekening = ?4)) DESC,
            c.sumber = 'resmi' DESC,
            LOWER(c.uraian) LIKE ?5 DESC,
            c.uraian, c.harga
         LIMIT ?6"
    )).map_err(|e| e.to_string())?;

    let rekening = kode_rekening.unwrap_or("");
    let awalan = format!("{}%", query.trim());
    let mut cari = |minimal: usize| -> rusqlite::Result<Vec<ShsItem>> {
        let minimal = minimal as i64;
        let mut isian: Vec<&dyn rusqlite::ToSql> =
            vec![&tahun_anggaran_id, &sumber, &minimal, &rekening, &awalan, &limit];
        isian.extend(kata.iter().map(|k| k as &dyn rusqlite::ToSql));
        stmt.query_map(isian.as_slice(), |row| Ok(ShsItem {
            id: row.get(0)?, jenis: row.get(1)?, sumber: row.get(2)?,
            kode: row.get(3)?, kode_kelompok: row.get(4)?, uraian_kelompok: row.get(5)?,
            id_sipd: row.get(6)?, uraian: row.get(7)?, spesifikasi: row.get(8)?,
            satuan: row.get(9)?, harga: row.get(10)?, kode_rekening: row.get(11)?,
        }))?.collect()
    };
    let mut hasil = cari(kata.len()).map_err(|e| e.to_string())?;
    if hasil.is_empty() && kata.len() > 1 {
        hasil = cari(kata.len().div_ceil(2)).map_err(|e| e.to_string())?;
    }
    Ok(hasil)
}

pub fn get_shs_rekening(conn: &Connection, shs_id: i64) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT kode_rekening FROM shs_rekening WHERE shs_id = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let result = stmt
        .query_map(rusqlite::params![shs_id], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2030, 1);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, 'A', 'Sub A');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (1, '5.1.02', 'Barang', 3);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id) VALUES (1, 1, 1);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 1);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'b');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'b');
            INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, harga) VALUES (1, 'Honor', 'Kali', 100);
        ").unwrap();
        conn
    }

    #[test]
    fn halaman_shs_menyaring_dan_membagi_di_database() {
        let conn = db();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (2, 2031, 0);
            INSERT INTO rekening (kode, uraian, level) VALUES ('5.1.09.09.099.99999', 'Belanja Khusus Uji', 6);
            INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, uraian, satuan, harga, kode_rekening) VALUES
                (1, 1, 'SSH', 'resmi', '1.2', 'Pena BIRU', 'Buah', 10, NULL),
                (2, 1, 'SSH', 'resmi', '1.1', 'Kertas 100%', 'Rim', 50, '5.1.09.09.099.99999, 5.1.03'),
                (3, 1, 'SBU', 'resmi', '8.1', 'Honor', 'Kali', 100, '5.1.03'),
                (4, 1, 'SSH', 'rencana', 'R1', 'Pena hijau', 'Buah', 10, NULL),
                (5, 1, 'HSPK', 'resmi', '9.1', '8.1.02.01', 'Kali', 0, NULL),
                (6, 2, 'SSH', 'resmi', '1.3', 'Pena biru', 'Buah', 10, NULL);
            INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (1, '5.1.09.09.099.99999'), (1, '5.1.02'), (3, '5.1.02');
        ").unwrap();
        let cari = |jenis: &str, kata: &str, halaman: i64, per: i64| {
            let h = halaman_shs(&conn, 1, "resmi", jenis, kata, halaman, per).unwrap();
            (h.baris.iter().map(|s| s.id).collect::<Vec<_>>(), h.total)
        };
        assert_eq!(cari("", "", 1, 3), (vec![5, 3, 2], 4));
        assert_eq!(cari("", "", 2, 3), (vec![1], 4));
        assert_eq!(cari("SSH", "", 1, 10), (vec![2, 1], 2));
        assert_eq!(cari("", "pena b", 1, 10), (vec![1], 1));
        // Tanda persen dicari apa adanya
        assert_eq!(cari("", "%", 1, 10), (vec![2], 1));
        // Nama rekening, dari shs_rekening maupun kolom lama
        assert_eq!(cari("", "khusus uji", 1, 10), (vec![2, 1], 2));
        // Kolom lama milik SHS 3 kalah oleh shs_rekening
        assert_eq!(cari("", "5.1.03", 1, 10), (vec![2], 1));
        let pena = halaman_shs(&conn, 1, "resmi", "", "pena", 1, 10).unwrap();
        assert_eq!(pena.baris[0].kode_rekening.as_deref(), Some("5.1.09.09.099.99999, 5.1.02"));

        let r = ringkasan_shs(&conn, 1).unwrap();
        let jumlah: Vec<_> = r.jumlah.iter().map(|j| (j.sumber.as_str(), j.jenis.as_str(), j.jumlah)).collect();
        assert_eq!(jumlah, [("rencana", "SSH", 1), ("resmi", "HSPK", 1), ("resmi", "SBU", 1), ("resmi", "SSH", 2)]);
        assert_eq!(r.jenis_bergeser, ["HSPK"]);
    }

    fn simpan(mut buku: rust_xlsxwriter::Workbook, nama: &str) -> String {
        let path = std::env::temp_dir().join(format!("aerarium-{}-{nama}.xlsx", std::process::id()));
        buku.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// Format ekspor Aerarium dan SIPD lama: satu baris Honor, satu baris Sewa tanpa ID.
    fn file_lama(nama: &str, harga: f64, judul: &[&str]) -> String {
        let mut buku = rust_xlsxwriter::Workbook::new();
        let lembar = buku.add_worksheet();
        lembar.write_row(0, 0, judul.iter().copied()).unwrap();
        for (baris, id, uraian) in [(1, "77", "Honor"), (2, "", "Sewa")] {
            lembar.write_row(baris, 0, ["8.1.02", "Kelompok", id, "8.1.02.01", uraian, "", "Kali"]).unwrap();
            lembar.write(baris, 7, harga).unwrap();
            lembar.write(baris, 8, "5.1.02, 5.1.03").unwrap();
        }
        simpan(buku, nama)
    }

    const JUDUL_LAMA: [&str; 9] =
        ["kode_kelompok", "uraian_kelompok", "id_sipd", "kode", "uraian", "spesifikasi", "satuan", "harga", "kode_rekening"];

    /// Format SIPD 2027: tiga baris judul, lalu judul kolom di baris 4.
    fn file_2027(nama: &str, jenis: &str) -> String {
        let mut buku = rust_xlsxwriter::Workbook::new();
        let lembar = buku.add_worksheet();
        lembar.write(0, 0, format!("Standar Biaya Umum ({jenis})")).unwrap();
        lembar.write(2, 0, "Tahun Anggaran 2027").unwrap();
        lembar.write_row(3, 0, ["No", "Kode Kelompok", "Uraian Kelompok", "ID Standar Harga", "Kode", "Uraian",
            "Spesifikasi", "Satuan", "Harga Satuan (Rp)", "TKDN\n(%)", "Kode Rekening", "Status"]).unwrap();
        for (baris, id, uraian) in [(4, "77", "Honor"), (5, "78", "Sewa")] {
            lembar.write(baris, 0, baris - 3).unwrap();
            lembar.write_row(baris, 1, ["8.1.02", "Kelompok", id, "8.1.02.01", uraian, "", "Kali"]).unwrap();
            lembar.write(baris, 8, 100.0).unwrap();
            lembar.write(baris, 9, 100.0).unwrap();
            lembar.write(baris, 10, "5.1.02\n5.1.03").unwrap();
        }
        simpan(buku, nama)
    }

    #[test]
    fn impor_menghubungkan_item_lama_dan_impor_ulang_memperbarui_harga() {
        let conn = db();
        let path = file_lama("shs", 100.0, &JUDUL_LAMA);
        let h = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap();
        assert_eq!((h.inserted, h.updated, h.item_tertaut), (2, 0, 1));
        assert!(tautan_shs::get_selisih_harga(&conn, 1).unwrap().is_empty());

        let path = file_lama("shs", 120.0, &["A", "B"]);
        let h = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((h.inserted, h.updated, h.item_tertaut), (0, 2, 0));
        let s = tautan_shs::get_selisih_harga(&conn, 1).unwrap();
        assert_eq!((s.len(), s[0].harga_item, s[0].harga_shs), (1, 100.0, 120.0));
    }

    #[test]
    fn format_2027_terbaca_dan_baris_bergeser_dibersihkan() {
        let conn = db();
        // Keadaan setelah impor lama: kolom bergeser, harga menjadi rekening
        conn.execute_batch("
            INSERT INTO shs (id, tahun_anggaran_id, jenis, sumber, kode, uraian, spesifikasi, satuan, harga, id_sipd) VALUES
                (50, 1, 'SBU', 'resmi', '77', '8.1.02.01', 'Honor', '', 0, 'Kelompok'),
                (51, 1, 'SSH', 'resmi', '1.1.12', 'Meja', NULL, 'Buah', 0, '9'),
                (52, 1, 'SBU', 'resmi', 'ID Standar Harga', 'Kode', 'Uraian', 'Spesifikasi', 0, 'Uraian Kelompok'),
                (53, 1, 'SBU', 'resmi', '8.1.02.09', 'Honor lama', NULL, 'Kali', 90, '70');
            INSERT INTO shs_rekening (shs_id, kode_rekening) VALUES (50, '329400'), (51, '7500');
            INSERT INTO rekening (kode, uraian, level) VALUES ('329400', '329400', 1), ('45000', 'Belanja', 1), ('Harga Satuan (Rp)', 'Harga Satuan (Rp)', 1);
            INSERT INTO kode_barang (kode, uraian) VALUES ('1', '8.1.02'), ('No', 'Kode Kelompok');
            UPDATE rincian_item SET shs_id = 50;
        ").unwrap();
        let path = file_2027("sbu", "SBU");
        let h = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!((h.inserted, h.rusak_dibersihkan, h.item_tertaut, h.skipped), (2, 2, 1, 0));
        assert_eq!((h.tahun_file, h.tidak_di_file.as_slice()), (Some(2027), [53].as_slice()));
        let s = &search_shs(&conn, 1, "honor", "resmi", None, 5).unwrap()[0];
        assert_eq!((s.kode.as_str(), s.satuan.as_str(), s.harga), ("8.1.02.01", "Kali", 100.0));
        assert_eq!((s.id_sipd.as_deref(), s.kode_kelompok.as_deref(), s.uraian_kelompok.as_deref()),
            (Some("77"), Some("8.1.02"), Some("Kelompok")));
        assert_eq!(s.kode_rekening.as_deref(), Some("5.1.02"));
        let n = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(get_shs_rekening(&conn, s.id).unwrap(), ["5.1.02", "5.1.03"]);
        assert_eq!(n("SELECT COUNT(*) FROM rekening WHERE kode IN ('329400', '45000', '7500', 'Harga Satuan (Rp)', '100')"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM kode_barang"), 1);
        assert_eq!(n("SELECT COUNT(*) FROM shs WHERE id = 51"), 1);
        assert_eq!(n("SELECT COUNT(*) FROM rincian_item WHERE harga = 100"), 1);
    }

    #[test]
    fn file_yang_tidak_dikenali_ditolak_tanpa_mengubah_apa_pun() {
        let conn = db();
        let mut buku = rust_xlsxwriter::Workbook::new();
        buku.add_worksheet().write_row(0, 0, ["Kode", "Uraian", "Satuan", "Nilai"]).unwrap();
        for (path, pesan) in [(simpan(buku, "asing"), "Harga Satuan"), (file_2027("ssh", "SSH"), "berisi SSH")] {
            let galat = import_shs_from_excel(&conn, &path, 1, "SBU").unwrap_err();
            std::fs::remove_file(path).unwrap();
            assert!(galat.contains(pesan), "{galat}");
        }
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM shs", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn harga_berupa_teks_terbaca() {
        let harga = |s: &str| baca_harga(&[Data::String(s.into())], 0);
        assert_eq!(harga("32,851,000.00"), Some(32_851_000.0));
        assert_eq!(harga("329.400"), Some(329_400.0));
        assert_eq!(harga("329.400,50"), Some(329_400.5));
        assert_eq!(harga("Tahun"), None);
    }

    #[test]
    fn pencarian_per_kata_dan_mendahulukan_rekening_yang_sama() {
        let conn = db();
        conn.execute_batch("
            INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, uraian, spesifikasi, satuan, harga, kode_rekening) VALUES
                (1, 1, 'rencana', 'a', 'Kertas HVS', 'A4 70 gram', 'Rim', 1, '5.1.02'),
                (2, 1, 'resmi', 'b', 'Kertas HVS', 'F4', 'Rim', 1, '5.2'),
                (3, 1, 'resmi', 'c', 'Kertas Buffalo', NULL, 'Pak', 1, '5.1.02');
        ").unwrap();
        let cari = |q: &str, sumber: &str| -> Vec<i64> {
            search_shs(&conn, 1, q, sumber, Some("5.1.02"), 10).unwrap().iter().map(|s| s.id).collect()
        };
        assert_eq!(cari("hvs kertas", "semua"), [1, 2]);
        assert_eq!(cari("a4 kertas", "semua"), [1]);
        assert_eq!(cari("kertas", "resmi"), [3, 2]);
        // Tidak ada yang memuat semua kata
        assert_eq!(cari("kertas buffalo merah", "semua"), [3]);
        assert!(cari(" ", "semua").is_empty());
    }
}
