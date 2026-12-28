use rusqlite::Connection;
use crate::commands::bandingkan::Sumber;
use crate::commands::pergeseran::{self, Pejabat};
use crate::commands::ruang_kerja;
use crate::models::anggaran::{
    Anggaran, TahapAnggaran, SuratEdaran, Penetapan, DasarHukum, Persetujuan,
    BuatSuratEdaranInput, TetapkanInput,
};

pub fn get_or_create(conn: &Connection, tahun_anggaran_id: i64) -> Result<Anggaran, String> {
    conn.execute(
        "INSERT OR IGNORE INTO anggaran (tahun_anggaran_id, tahap) VALUES (?1, 'bebas')",
        rusqlite::params![tahun_anggaran_id],
    ).map_err(|e| e.to_string())?;
    get_by_tahun(conn, tahun_anggaran_id)
}

pub fn get_by_tahun(conn: &Connection, tahun_anggaran_id: i64) -> Result<Anggaran, String> {
    conn.query_row(
        "SELECT id, tahun_anggaran_id, tahap, catatan, created_at
         FROM anggaran WHERE tahun_anggaran_id = ?1",
        rusqlite::params![tahun_anggaran_id],
        |row| {
            let tahap_str: String = row.get(2)?;
            Ok(Anggaran {
                id: row.get(0)?,
                tahun_anggaran_id: row.get(1)?,
                tahap: TahapAnggaran::from_str(&tahap_str).unwrap_or(TahapAnggaran::Bebas),
                catatan: row.get(3)?,
                created_at: row.get(4)?,
            })
        },
    ).map_err(|e| e.to_string())
}

pub fn get_by_id(conn: &Connection, id: i64) -> Result<Anggaran, String> {
    conn.query_row(
        "SELECT id, tahun_anggaran_id, tahap, catatan, created_at
         FROM anggaran WHERE id = ?1",
        rusqlite::params![id],
        |row| {
            let tahap_str: String = row.get(2)?;
            Ok(Anggaran {
                id: row.get(0)?,
                tahun_anggaran_id: row.get(1)?,
                tahap: TahapAnggaran::from_str(&tahap_str).unwrap_or(TahapAnggaran::Bebas),
                catatan: row.get(3)?,
                created_at: row.get(4)?,
            })
        },
    ).map_err(|e| e.to_string())
}

pub fn update_tahap(conn: &Connection, id: i64, tahap: &str) -> Result<(), String> {
    TahapAnggaran::from_str(tahap)
        .ok_or_else(|| format!("Tahap tidak valid: {}", tahap))?;
    let lama = get_by_id(conn, id)?.tahap.as_str().to_string();
    if lama == tahap {
        return Ok(());
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE anggaran SET tahap = ?1 WHERE id = ?2",
        rusqlite::params![tahap, id],
    ).map_err(|e| e.to_string())?;
    // Rekam otomatis supaya momen ganti tahap selalu punya titik simpan
    let isi = ruang_kerja::baca_isi(&tx, id)?;
    if !isi.sub_kegiatan.is_empty() {
        let pesan = format!("Tahap diubah: {} → {}", lama, tahap);
        ruang_kerja::simpan_rekam(&tx, id, &isi, Some(&pesan), "otomatis")?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn update_catatan(conn: &Connection, id: i64, catatan: Option<String>) -> Result<(), String> {
    conn.execute(
        "UPDATE anggaran SET catatan = ?1 WHERE id = ?2",
        rusqlite::params![catatan, id],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_dashboard_summary(conn: &Connection, tahun_anggaran_id: i64) -> Result<(f64, f64, i64), String> {
    let anggaran = get_by_tahun(conn, tahun_anggaran_id)?;
    conn.query_row(
        // Rincian dihitung di subquery: JOIN langsung ke rincian_item akan
        // menggandakan pagu sebanyak jumlah item.
        "SELECT
            COALESCE(SUM(ask.pagu), 0.0),
            COALESCE(SUM((
                SELECT SUM(ri.volume * COALESCE(ri.koef2,1.0) * COALESCE(ri.koef3,1.0)
                    * COALESCE(ri.koef4,1.0) * ri.harga * (1.0 + ri.ppn/100.0))
                FROM rincian_rekening rrek
                JOIN rincian_pengelompokan rp ON rp.rincian_rekening_id = rrek.id
                JOIN rincian_keterangan rk ON rk.rincian_pengelompokan_id = rp.id
                JOIN rincian_item ri ON ri.rincian_keterangan_id = rk.id
                WHERE rrek.anggaran_sub_kegiatan_id = ask.id
            )), 0.0),
            COUNT(*)
         FROM anggaran_sub_kegiatan ask
         WHERE ask.anggaran_id = ?1",
        rusqlite::params![anggaran.id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).map_err(|e| e.to_string())
}

pub fn get_surat_edaran(conn: &Connection, anggaran_id: i64) -> Result<Vec<SuratEdaran>, String> {
    let mut stmt = conn.prepare(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, catatan, created_at
         FROM surat_edaran WHERE anggaran_id = ?1 ORDER BY created_at"
    ).map_err(|e| e.to_string())?;
    let result = stmt.query_map(rusqlite::params![anggaran_id], |row| {
        Ok(SuratEdaran {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            catatan: row.get(5)?,
            created_at: row.get(6)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok()).collect();
    Ok(result)
}

pub fn buat_surat_edaran(conn: &Connection, input: BuatSuratEdaranInput) -> Result<SuratEdaran, String> {
    conn.execute(
        "INSERT INTO surat_edaran (anggaran_id, jenis, nomor, tanggal, catatan)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![input.anggaran_id, input.jenis, input.nomor, input.tanggal, input.catatan],
    ).map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    conn.query_row(
        "SELECT id, anggaran_id, jenis, nomor, tanggal, catatan, created_at
         FROM surat_edaran WHERE id = ?1",
        rusqlite::params![id],
        |row| Ok(SuratEdaran {
            id: row.get(0)?,
            anggaran_id: row.get(1)?,
            jenis: row.get(2)?,
            nomor: row.get(3)?,
            tanggal: row.get(4)?,
            catatan: row.get(5)?,
            created_at: row.get(6)?,
        }),
    ).map_err(|e| e.to_string())
}

pub fn hapus_surat_edaran(conn: &Connection, id: i64) -> Result<(), String> {
    let dipakai: bool = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM penetapan WHERE surat_edaran_id = ?1)", [id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if dipakai {
        return Err("Surat Edaran ini menjadi dasar tag resmi, jadi tidak bisa dihapus".into());
    }
    conn.execute("DELETE FROM surat_edaran WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Kolom untuk `baca_penetapan`. Penetapan format lama tidak punya `rekening`.
const KOLOM_PENETAPAN: &str = "id, anggaran_id, jenis, nomor, tanggal, surat_edaran_id, perda_nomor, perda_tanggal,
    perkada_nomor, perkada_tanggal, created_at, rekam_id, dasar_id, pergeseran_ke, persetujuan_json,
    CASE WHEN rekam_id IS NOT NULL THEN 1
         WHEN json_valid(data_json) THEN json_type(data_json, '$.sub_kegiatan[0].rekening') IS NOT NULL
         ELSE 0 END AS sampai_item";

fn baca_penetapan(row: &rusqlite::Row) -> rusqlite::Result<Penetapan> {
    let jenis: String = row.get("jenis")?;
    let pergeseran_ke: Option<i64> = row.get("pergeseran_ke")?;
    let persetujuan: Option<String> = row.get("persetujuan_json")?;
    let dasar = DasarHukum {
        nomor: row.get("nomor")?,
        tanggal: row.get("tanggal")?,
        surat_edaran_id: row.get("surat_edaran_id")?,
        perda_nomor: row.get("perda_nomor")?,
        perda_tanggal: row.get("perda_tanggal")?,
        perkada_nomor: row.get("perkada_nomor")?,
        perkada_tanggal: row.get("perkada_tanggal")?,
        persetujuan: match persetujuan {
            None => Vec::new(),
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))?,
        },
    };
    Ok(Penetapan {
        id: row.get("id")?,
        anggaran_id: row.get("anggaran_id")?,
        kurang: dasar_yang_kurang(&jenis, &dasar),
        nama: nama_tag(&jenis, pergeseran_ke),
        dasar_id: row.get("dasar_id")?,
        pergeseran_ke,
        jenis,
        dasar,
        created_at: row.get("created_at")?,
        rekam_id: row.get("rekam_id")?,
        sampai_item: row.get("sampai_item")?,
    })
}

/// Urut menurut tanggal dokumennya, karena rekam lama bisa diberi tag belakangan.
pub fn get_penetapan(conn: &Connection, anggaran_id: i64) -> Result<Vec<Penetapan>, String> {
    conn.prepare(&format!(
        "SELECT {KOLOM_PENETAPAN} FROM penetapan WHERE anggaran_id = ?1
         ORDER BY COALESCE(NULLIF(tanggal, ''), date(created_at)), id"
    ))
    .map_err(|e| e.to_string())?
    .query_map([anggaran_id], baca_penetapan)
    .map_err(|e| e.to_string())?
    .collect::<Result<_, _>>()
    .map_err(|e| e.to_string())
}

pub fn nama_tag(jenis: &str, pergeseran_ke: Option<i64>) -> String {
    match (jenis.strip_prefix("PERGESERAN_"), pergeseran_ke) {
        (Some(induk), Some(ke)) => format!("Pergeseran {induk} {ke}"),
        (Some(induk), None) => format!("Pergeseran {induk}"),
        _ => jenis.to_string(),
    }
}

fn kosong(isi: &Option<String>) -> bool {
    isi.as_deref().map_or(true, |s| s.trim().is_empty())
}

/// Dasar hukum menurut Permendagri 77/2020: RKA disusun berdasarkan SE Kepala Daerah,
/// APBD ditetapkan dengan Perda dan Perkada Penjabaran, DPA/DPPA disahkan PPKD setelah
/// keduanya, dan pergeseran disahkan PPKD setelah disetujui pejabat menurut tingkatnya.
fn dasar_yang_kurang(jenis: &str, d: &DasarHukum) -> Vec<String> {
    if jenis.starts_with("PERGESERAN_") {
        let mut kurang = Vec::new();
        for p in &d.persetujuan {
            let Some(pejabat) = Pejabat::dari_kode(&p.pejabat) else { continue };
            if pejabat.wajib_bernomor() && kosong(&p.nomor) {
                kurang.push(format!("nomor {}", pejabat.dokumen()));
            }
            if kosong(&p.tanggal) {
                kurang.push(format!("tanggal {}", pejabat.dokumen()));
            }
        }
        if kosong(&d.tanggal) {
            kurang.push("tanggal pengesahan PPKD".into());
        }
        return kurang;
    }
    if jenis == "RKA" {
        return if d.surat_edaran_id.is_none() { vec!["Surat Edaran Kepala Daerah".into()] } else { vec![] };
    }
    let apbd = if jenis == "DPPA" { "Perubahan APBD" } else { "APBD" };
    let mut wajib = vec![
        (&d.perda_nomor, format!("nomor Perda {apbd}")),
        (&d.perda_tanggal, format!("tanggal Perda {apbd}")),
        (&d.perkada_nomor, format!("nomor Perkada Penjabaran {apbd}")),
        (&d.perkada_tanggal, format!("tanggal Perkada Penjabaran {apbd}")),
    ];
    if jenis != "APBD" {
        wajib.push((&d.tanggal, format!("tanggal pengesahan {jenis}")));
    }
    wajib.into_iter()
        .filter(|(isi, _)| kosong(isi))
        .map(|(_, nama)| nama)
        .collect()
}

/// Menolak yang bukan tanggal kalender, mis. 30 Februari.
fn periksa_tanggal(conn: &Connection, tanggal: &str) -> Result<(), String> {
    let sah: bool = conn
        .query_row("SELECT date(?1) IS ?1", [tanggal], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if sah { Ok(()) } else { Err(format!("Tanggal tidak valid: {tanggal}")) }
}

/// Rapikan dan periksa dasar hukum pergeseran. `wajib` adalah persetujuan yang harus ada;
/// yang diambil dari isian pengguna hanya nomor dan tanggalnya.
fn periksa_dasar_pergeseran(
    conn: &Connection,
    jenis: &str,
    asal: &Penetapan,
    wajib: &[Persetujuan],
    d: DasarHukum,
) -> Result<DasarHukum, String> {
    let rapi = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let persetujuan = wajib
        .iter()
        .map(|w| {
            let isian = d.persetujuan.iter().find(|p| p.pejabat == w.pejabat).cloned().unwrap_or_default();
            Persetujuan { nomor: rapi(isian.nomor), tanggal: rapi(isian.tanggal), ..w.clone() }
        })
        .collect();
    let d = DasarHukum { nomor: rapi(d.nomor), tanggal: rapi(d.tanggal), persetujuan, ..Default::default() };
    let kurang = dasar_yang_kurang(jenis, &d);
    if !kurang.is_empty() {
        return Err(format!("Dasar hukum pergeseran belum lengkap: {}", kurang.join(", ")));
    }
    let tanggal_persetujuan = || d.persetujuan.iter().filter_map(|p| p.tanggal.as_ref());
    for tanggal in d.tanggal.iter().chain(tanggal_persetujuan()) {
        periksa_tanggal(conn, tanggal)?;
    }
    if tanggal_persetujuan().any(|t| Some(t) > d.tanggal.as_ref()) {
        return Err("Tanggal pengesahan PPKD lebih awal dari persetujuan yang menjadi dasarnya".into());
    }
    if d.tanggal < asal.dasar.tanggal {
        return Err(format!("Tanggal pengesahan lebih awal dari {} yang digeser", asal.nama));
    }
    Ok(d)
}

/// Rapikan dan periksa dasar hukum. Error menyebut semua yang kurang sekaligus.
fn periksa_dasar(conn: &Connection, anggaran_id: i64, jenis: &str, d: DasarHukum) -> Result<DasarHukum, String> {
    if !["RKA", "APBD", "DPA", "DPPA"].contains(&jenis) {
        return Err(format!("Jenis tag tidak dikenal: {jenis}"));
    }
    let rapi = |s: Option<String>| s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut d = DasarHukum {
        nomor: rapi(d.nomor),
        tanggal: rapi(d.tanggal),
        surat_edaran_id: d.surat_edaran_id,
        perda_nomor: rapi(d.perda_nomor),
        perda_tanggal: rapi(d.perda_tanggal),
        perkada_nomor: rapi(d.perkada_nomor),
        perkada_tanggal: rapi(d.perkada_tanggal),
        persetujuan: Vec::new(),
    };
    let kurang = dasar_yang_kurang(jenis, &d);
    if !kurang.is_empty() {
        return Err(format!("Dasar hukum {jenis} belum lengkap: {}", kurang.join(", ")));
    }
    let se = match d.surat_edaran_id {
        None => None,
        Some(id) => Some(
            get_surat_edaran(conn, anggaran_id)?
                .into_iter()
                .find(|s| s.id == id)
                .ok_or("Surat Edaran tidak ditemukan di tahun anggaran ini")?,
        ),
    };
    match (jenis, se) {
        ("RKA", Some(se)) => {
            d = DasarHukum { nomor: Some(se.nomor), tanggal: Some(se.tanggal), surat_edaran_id: Some(se.id), ..Default::default() };
        }
        ("APBD", _) => {
            d.nomor = d.perda_nomor.clone();
            d.tanggal = d.perda_tanggal.clone();
        }
        _ => {}
    }
    if jenis != "RKA" {
        for tanggal in [&d.tanggal, &d.perda_tanggal, &d.perkada_tanggal].into_iter().flatten() {
            periksa_tanggal(conn, tanggal)?;
        }
        if jenis != "APBD" && (d.tanggal < d.perda_tanggal || d.tanggal < d.perkada_tanggal) {
            return Err(format!("Tanggal pengesahan {jenis} lebih awal dari Perda atau Perkada yang menjadi dasarnya"));
        }
    }
    Ok(d)
}

/// Beri tag resmi pada sebuah rekam anggaran utama, atau pada isi anggaran utama saat
/// ini, yang direkam dulu. Uji coba tidak pernah diberi tag.
///
/// Untuk pergeseran, isinya dibandingkan dengan DPA, DPPA, atau pergeseran terakhir, dan
/// persetujuan yang wajib ditentukan dari yang berubah.
pub fn tetapkan(conn: &Connection, input: TetapkanInput) -> Result<Penetapan, String> {
    let TetapkanInput { anggaran_id, jenis, rekam_id, dasar } = input;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let asal = match jenis.starts_with("PERGESERAN_") {
        false => None,
        true => {
            let asal = pergeseran::asal(&tx, anggaran_id)?
                .ok_or("Belum ada tag DPA atau DPPA, jadi belum ada yang bisa digeser secara resmi")?;
            if pergeseran::jenis_berikutnya(&asal) != jenis {
                return Err(format!("Tag terakhir adalah {}, jadi pergeserannya bukan {}", asal.nama, nama_tag(&jenis, None)));
            }
            Some(asal)
        }
    };
    let pergeseran_ke = asal.as_ref().map(|a| a.pergeseran_ke.unwrap_or(0) + 1);
    let nama = nama_tag(&jenis, pergeseran_ke);
    let rekam_id = match rekam_id {
        Some(id) => {
            let (rekam, _) = ruang_kerja::rekam_by_id(&tx, id)?;
            if rekam.anggaran_id != anggaran_id {
                return Err("Rekam itu milik tahun anggaran lain".into());
            }
            if rekam.uji_coba_id.is_some() {
                return Err("Rekam uji coba tidak bisa diberi tag. Terapkan dulu uji cobanya ke anggaran utama.".into());
            }
            id
        }
        None => {
            ruang_kerja::wajib_di_utama(&tx, anggaran_id, "Tag untuk isi saat ini dibuat")?;
            let isi = ruang_kerja::baca_isi(&tx, anggaran_id)?;
            if isi.sub_kegiatan.is_empty() {
                return Err("Anggaran masih kosong, belum ada yang bisa diberi tag".into());
            }
            // Nomor tidak ditulis di pesan: pesan rekam tetap, sedangkan nomor bisa diperbaiki
            ruang_kerja::simpan_rekam(&tx, anggaran_id, &isi, Some(&format!("Penetapan {nama}")), "penetapan")?
        }
    };
    let d = match &asal {
        None => periksa_dasar(&tx, anggaran_id, &jenis, dasar)?,
        Some(asal) => {
            let wajib = pergeseran::periksa(&tx, Sumber::Penetapan { id: asal.id }, Sumber::Rekam { id: rekam_id })?.persetujuan();
            if wajib.is_empty() {
                return Err(format!("Tidak ada yang bergeser sejak {}", asal.nama));
            }
            periksa_dasar_pergeseran(&tx, &jenis, asal, &wajib, dasar)?
        }
    };
    let sudah: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM penetapan WHERE rekam_id = ?1 AND jenis = ?2)",
            rusqlite::params![rekam_id, jenis],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if sudah {
        return Err(format!("Rekam ini sudah diberi tag {nama}"));
    }
    tx.execute(
        "INSERT INTO penetapan (anggaran_id, jenis, nomor, tanggal, surat_edaran_id, perda_nomor, perda_tanggal,
            perkada_nomor, perkada_tanggal, dasar_id, pergeseran_ke, persetujuan_json, rekam_id, data_json)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?11, ?12, ?13, id, data_json FROM rekam WHERE id = ?10",
        rusqlite::params![
            anggaran_id, jenis, d.nomor, d.tanggal, d.surat_edaran_id, d.perda_nomor, d.perda_tanggal,
            d.perkada_nomor, d.perkada_tanggal, rekam_id, asal.map(|a| a.id), pergeseran_ke, json_persetujuan(&d)?
        ],
    ).map_err(|e| e.to_string())?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO jejak_rekam (anggaran_id, entitas, entitas_id, aksi, pesan)
         VALUES (?1, 'penetapan', ?2, 'tetapkan', ?3)",
        rusqlite::params![anggaran_id, id, format!("Ditetapkan sebagai {nama}")],
    ).map_err(|e| e.to_string())?;
    let hasil = get_penetapan_by_id(&tx, id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

fn json_persetujuan(d: &DasarHukum) -> Result<Option<String>, String> {
    if d.persetujuan.is_empty() {
        return Ok(None);
    }
    serde_json::to_string(&d.persetujuan).map(Some).map_err(|e| e.to_string())
}

/// Perbaiki salah ketik atau lengkapi dasar hukum. Isi yang diberi tag tidak berubah,
/// dan nilai lamanya tercatat di jejak_rekam.
pub fn perbaiki_dasar_hukum(conn: &Connection, id: i64, dasar: DasarHukum) -> Result<Penetapan, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let lama = get_penetapan_by_id(&tx, id)?;
    let d = match lama.dasar_id {
        None => periksa_dasar(&tx, lama.anggaran_id, &lama.jenis, dasar)?,
        Some(asal) => {
            let asal = get_penetapan_by_id(&tx, asal)?;
            periksa_dasar_pergeseran(&tx, &lama.jenis, &asal, &lama.dasar.persetujuan, dasar)?
        }
    };
    // Tag diurutkan menurut tanggal, jadi pergeseran tidak boleh mendahului yang digesernya
    let sesudah = get_penetapan(&tx, lama.anggaran_id)?
        .into_iter()
        .find(|p| p.dasar_id == Some(id) && p.dasar.tanggal < d.tanggal);
    if let Some(p) = sesudah {
        return Err(format!("Tanggalnya melewati {}, yang bergeser dari tag ini", p.nama));
    }
    if d != lama.dasar {
        tx.execute(
            "UPDATE penetapan SET nomor = ?2, tanggal = ?3, surat_edaran_id = ?4, perda_nomor = ?5,
                perda_tanggal = ?6, perkada_nomor = ?7, perkada_tanggal = ?8, persetujuan_json = ?9 WHERE id = ?1",
            rusqlite::params![
                id, d.nomor, d.tanggal, d.surat_edaran_id, d.perda_nomor, d.perda_tanggal,
                d.perkada_nomor, d.perkada_tanggal, json_persetujuan(&d)?
            ],
        ).map_err(|e| e.to_string())?;
        let json = |d: &DasarHukum| serde_json::to_string(d).map_err(|e| e.to_string());
        tx.execute(
            "INSERT INTO jejak_rekam (anggaran_id, entitas, entitas_id, aksi, nilai_lama, nilai_baru, pesan)
             VALUES (?1, 'penetapan', ?2, 'perbaiki_dasar_hukum', ?3, ?4, ?5)",
            rusqlite::params![
                lama.anggaran_id, id, json(&lama.dasar)?, json(&d)?,
                format!("Dasar hukum {} diperbaiki", lama.nama)
            ],
        ).map_err(|e| e.to_string())?;
    }
    let hasil = get_penetapan_by_id(&tx, id)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct SubKegiatanDiff {
    pub master_sub_kegiatan_id: i64,
    pub kode: String,
    pub uraian: String,
    pub pagu_a: Option<f64>,
    pub pagu_b: Option<f64>,
    pub total_rincian_a: Option<f64>,
    pub total_rincian_b: Option<f64>,
    pub selisih_pagu: f64,
    pub selisih_rincian: f64,
    pub status: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct PerbandinganResult {
    pub penetapan_a: Penetapan,
    pub penetapan_b: Penetapan,
    pub sub_kegiatan: Vec<SubKegiatanDiff>,
    pub total_pagu_a: f64,
    pub total_pagu_b: f64,
    pub total_rincian_a: f64,
    pub total_rincian_b: f64,
}

pub fn bandingkan_penetapan(conn: &Connection, id_a: i64, id_b: i64) -> Result<PerbandinganResult, String> {
    let pen_a = get_penetapan_by_id(conn, id_a)?;
    let pen_b = get_penetapan_by_id(conn, id_b)?;
    let snap_a: serde_json::Value = serde_json::from_str(&get_penetapan_json(conn, id_a)?).map_err(|e| e.to_string())?;
    let snap_b: serde_json::Value = serde_json::from_str(&get_penetapan_json(conn, id_b)?).map_err(|e| e.to_string())?;
    use std::collections::HashMap;
    let parse_snap = |snap: &serde_json::Value| -> HashMap<i64, (String, String, f64, f64)> {
        snap["sub_kegiatan"].as_array().unwrap_or(&vec![]).iter().filter_map(|s| {
            Some((s["master_sub_kegiatan_id"].as_i64()?, (
                s["kode"].as_str()?.to_string(),
                s["uraian"].as_str()?.to_string(),
                s["pagu"].as_f64().unwrap_or(0.0),
                s["total_rincian"].as_f64().unwrap_or(0.0),
            )))
        }).collect()
    };
    let map_a = parse_snap(&snap_a);
    let map_b = parse_snap(&snap_b);
    let mut all_keys: Vec<i64> = map_a.keys().chain(map_b.keys()).cloned().collect();
    all_keys.sort(); all_keys.dedup();
    let mut diffs = Vec::new();
    let (mut tpa, mut tpb, mut tra, mut trb) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for msk_id in all_keys {
        let (kode, uraian) = map_a.get(&msk_id).or_else(|| map_b.get(&msk_id))
            .map(|(k,u,_,_)| (k.clone(), u.clone())).unwrap_or_default();
        let (pa, ta) = map_a.get(&msk_id).map(|v| (Some(v.2), Some(v.3))).unwrap_or((None,None));
        let (pb, tb) = map_b.get(&msk_id).map(|v| (Some(v.2), Some(v.3))).unwrap_or((None,None));
        tpa += pa.unwrap_or(0.0); tpb += pb.unwrap_or(0.0);
        tra += ta.unwrap_or(0.0); trb += tb.unwrap_or(0.0);
        let status = match (pa, pb) {
            (None, Some(_)) => "tambah", (Some(_), None) => "hapus",
            (Some(a), Some(b)) if (a-b).abs() < 0.01 => "sama", _ => "ubah",
        }.to_string();
        diffs.push(SubKegiatanDiff {
            master_sub_kegiatan_id: msk_id, kode, uraian,
            pagu_a: pa, pagu_b: pb, total_rincian_a: ta, total_rincian_b: tb,
            selisih_pagu: pb.unwrap_or(0.0) - pa.unwrap_or(0.0),
            selisih_rincian: tb.unwrap_or(0.0) - ta.unwrap_or(0.0),
            status,
        });
    }
    diffs.sort_by(|a,b| a.kode.cmp(&b.kode));
    Ok(PerbandinganResult { penetapan_a: pen_a, penetapan_b: pen_b, sub_kegiatan: diffs,
        total_pagu_a: tpa, total_pagu_b: tpb, total_rincian_a: tra, total_rincian_b: trb })
}

pub fn get_penetapan_by_id(conn: &Connection, id: i64) -> Result<Penetapan, String> {
    conn.query_row(
        &format!("SELECT {KOLOM_PENETAPAN} FROM penetapan WHERE id = ?1"),
        rusqlite::params![id],
        baca_penetapan,
    ).map_err(|e| e.to_string())
}

pub fn get_penetapan_json(conn: &Connection, id: i64) -> Result<String, String> {
    conn.query_row("SELECT data_json FROM penetapan WHERE id = ?1",
        rusqlite::params![id], |row| row.get(0)).map_err(|e| e.to_string())
}
