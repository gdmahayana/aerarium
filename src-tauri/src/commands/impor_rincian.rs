//! Impor rincian belanja sampai item dari CSV, satu baris per item.
//!
//! Kolom wajib: `kode_sub_kegiatan`, `kode_rekening`, `uraian_rekening`, `kelompok`,
//! `keterangan`, `uraian`, `koef1`, `satuan1`, `harga`. Opsional: `no_kelompok`,
//! `no_keterangan`, `sumber_dana`, `spesifikasi`, `koef2`..`satuan4`, `ppn_persen`, `jumlah`.
//!
//! Isinya masuk ke ruang kerja: anggaran utama, atau uji coba yang sedang aktif.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::impor_pagu::baca_rupiah;
use super::nomenklatur::{baca_teks, kunci_kode, pembaca_csv, rapikan};
use super::ruang_kerja;

#[derive(Debug)]
struct Item {
    uraian: String,
    spesifikasi: String,
    koef: Vec<(f64, String)>,
    harga: f64,
    ppn: f64,
}

#[derive(Debug)]
struct Keterangan {
    nomor: String,
    label: String,
    item: Vec<Item>,
}

#[derive(Debug)]
struct Kelompok {
    nomor: String,
    label: String,
    sumber_dana: String,
    keterangan: Vec<Keterangan>,
}

#[derive(Debug)]
struct Rekening {
    kode: String,
    uraian: String,
    kelompok: Vec<Kelompok>,
}

#[derive(Debug)]
struct Sub {
    kode: String,
    rekening: Vec<Rekening>,
}

impl Item {
    fn total(&self) -> f64 {
        self.koef.iter().map(|k| k.0).product::<f64>() * self.harga * (1.0 + self.ppn / 100.0)
    }
}

impl Sub {
    fn semua_item(&self) -> impl Iterator<Item = &Item> {
        self.rekening.iter().flat_map(|r| &r.kelompok).flat_map(|k| &k.keterangan).flat_map(|k| &k.item)
    }

    fn total(&self) -> f64 {
        self.semua_item().map(Item::total).sum()
    }
}

#[derive(Debug, Serialize)]
pub struct BedaPagu {
    pub kode: String,
    pub pagu: f64,
    pub rincian: f64,
}

#[derive(Debug, Default, Serialize)]
pub struct HasilImporRincian {
    pub total_file: f64,
    pub item_file: usize,
    /// Sub kegiatan yang belum ada di anggaran; pagunya disamakan dengan rinciannya.
    pub sub_baru: usize,
    pub sub_diisi: usize,
    pub item_masuk: usize,
    /// Sub kegiatan yang sudah punya rincian. Hanya diganti bila diminta.
    pub sudah_berisi: Vec<String>,
    /// Punya realisasi atau item terkunci, jadi tidak pernah diganti lewat impor.
    pub terkunci: Vec<String>,
    /// Sub kegiatan yang diisi tetapi pagunya tidak sama dengan rinciannya. Pagu dibiarkan.
    pub beda_pagu: Vec<BedaPagu>,
    pub rekening_baru: Vec<String>,
    pub sumber_dana_baru: Vec<String>,
    pub item_tertaut_shs: usize,
    /// Nama uji coba yang sedang aktif, tempat isi file akan masuk.
    pub uji_coba: Option<String>,
}

/// Hitung akibat impor tanpa mengubah database.
pub fn periksa(conn: &Connection, anggaran_id: i64, path: &str, timpa: bool) -> Result<HasilImporRincian, String> {
    let isi = baca_csv(&baca_teks(path)?)?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    // tx tidak di-commit, jadi semuanya dibatalkan saat keluar dari fungsi
    terapkan(&tx, anggaran_id, &isi, timpa)
}

/// Rincian yang sudah ada hanya diganti bila `timpa` true. Isi sebelum dan sesudah
/// impor direkam, jadi impor selalu bisa dibatalkan dari Jejak Rekam.
pub fn impor(conn: &Connection, anggaran_id: i64, path: &str, timpa: bool) -> Result<HasilImporRincian, String> {
    let isi = baca_csv(&baca_teks(path)?)?;
    let nama = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    impor_isi(conn, anggaran_id, &isi, &nama, timpa)
}

fn impor_isi(conn: &Connection, anggaran_id: i64, isi: &[Sub], nama: &str, timpa: bool) -> Result<HasilImporRincian, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    if !ruang_kerja::baca_isi(&tx, anggaran_id)?.sub_kegiatan.is_empty() {
        ruang_kerja::amankan(&tx, anggaran_id, &format!("Sebelum impor rincian {nama}"))?;
    }
    let hasil = terapkan(&tx, anggaran_id, isi, timpa)?;
    if hasil.sub_diisi > 0 {
        ruang_kerja::amankan(&tx, anggaran_id, &format!("Impor rincian {nama}"))?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(hasil)
}

// ── Baca file ────────────────────────────────────────────────────────────────

const WAJIB: [&str; 9] = [
    "kode_sub_kegiatan", "kode_rekening", "uraian_rekening", "kelompok", "keterangan",
    "uraian", "koef1", "satuan1", "harga",
];

fn cari_atau_tambah<T>(daftar: &mut Vec<T>, sama: impl Fn(&T) -> bool, baru: impl FnOnce() -> T) -> &mut T {
    let i = daftar.iter().position(sama).unwrap_or_else(|| {
        daftar.push(baru());
        daftar.len() - 1
    });
    &mut daftar[i]
}

fn baca_csv(teks: &str) -> Result<Vec<Sub>, String> {
    let mut kepala: Option<Vec<String>> = None;
    let mut hasil: Vec<Sub> = Vec::new();
    for rekaman in pembaca_csv(teks).records() {
        let rekaman = rekaman.map_err(|e| format!("CSV tidak bisa dibaca: {e}"))?;
        let nomor = rekaman.position().map_or(0, |p| p.line());
        let Some(kolom) = &kepala else {
            let nama: Vec<String> = rekaman.iter().map(|s| rapikan(s).to_lowercase()).collect();
            if nama.iter().any(|n| n == WAJIB[0]) {
                let kurang: Vec<&str> = WAJIB.into_iter().filter(|w| !nama.iter().any(|n| n == w)).collect();
                if !kurang.is_empty() {
                    return Err(format!("Kolom tidak ada di file: {}", kurang.join(", ")));
                }
                kepala = Some(nama);
            }
            continue;
        };
        let sel = |nama: &str| {
            kolom.iter().position(|k| k == nama).and_then(|i| rekaman.get(i)).map(rapikan).unwrap_or_default()
        };
        let angka = |nama: &str| {
            baca_rupiah(&sel(nama)).ok_or_else(|| format!("Kolom {nama} di baris {nomor} tidak dikenali: \"{}\"", sel(nama)))
        };
        if rekaman.iter().all(|s| s.trim().is_empty()) {
            continue;
        }
        let (kode_sub, kode_rek) = (sel("kode_sub_kegiatan"), sel("kode_rekening"));
        if kode_sub.is_empty() || kode_rek.is_empty() {
            return Err(format!("Kode sub kegiatan atau kode rekening di baris {nomor} kosong"));
        }

        let mut koef = vec![(angka("koef1")?, sel("satuan1"))];
        for i in 2..=4 {
            let k = format!("koef{i}");
            if !sel(&k).is_empty() {
                koef.push((angka(&k)?, sel(&format!("satuan{i}"))));
            }
        }
        let keterangan = sel("keterangan");
        // Item gaji di SIPD tidak punya uraian; namanya ada di keterangan
        let uraian = Some(sel("uraian")).filter(|u| !u.is_empty()).unwrap_or_else(|| keterangan.clone());
        if uraian.is_empty() {
            return Err(format!("Uraian dan keterangan di baris {nomor} kosong"));
        }
        let ppn = if sel("ppn_persen").is_empty() { 0.0 } else { angka("ppn_persen")? };
        let item = Item { uraian, spesifikasi: sel("spesifikasi"), koef, harga: angka("harga")?, ppn };
        if !sel("jumlah").is_empty() {
            let jumlah = angka("jumlah")?;
            // SIPD membulatkan ke rupiah
            if (item.total() - jumlah).abs() >= 1.0 {
                return Err(format!(
                    "Jumlah di baris {nomor} ({jumlah}) tidak sama dengan koefisien x harga ({})", item.total()
                ));
            }
        }

        let sub = cari_atau_tambah(&mut hasil, |s| kunci_kode(&s.kode) == kunci_kode(&kode_sub),
            || Sub { kode: kode_sub.clone(), rekening: Vec::new() });
        let rek = cari_atau_tambah(&mut sub.rekening, |r| r.kode == kode_rek,
            || Rekening { kode: kode_rek.clone(), uraian: sel("uraian_rekening"), kelompok: Vec::new() });
        let (no_kel, kel, sd) = (sel("no_kelompok"), sel("kelompok"), sel("sumber_dana"));
        let kelompok = cari_atau_tambah(&mut rek.kelompok,
            |k| k.nomor == no_kel && k.label == kel && k.sumber_dana == sd,
            || Kelompok { nomor: no_kel.clone(), label: kel.clone(), sumber_dana: sd.clone(), keterangan: Vec::new() });
        let no_ket = sel("no_keterangan");
        cari_atau_tambah(&mut kelompok.keterangan, |k| k.nomor == no_ket && k.label == keterangan,
            || Keterangan { nomor: no_ket.clone(), label: keterangan.clone(), item: Vec::new() })
            .item.push(item);
    }
    if kepala.is_none() {
        return Err(format!("File harus punya kepala kolom: {}", WAJIB.join(", ")));
    }
    if hasil.is_empty() {
        return Err("Tidak ada item di file ini".into());
    }
    Ok(hasil)
}

// ── Tulis ke ruang kerja ─────────────────────────────────────────────────────

fn terapkan(conn: &Connection, anggaran_id: i64, isi: &[Sub], timpa: bool) -> Result<HasilImporRincian, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let tahun_id: i64 = conn
        .query_row("SELECT tahun_anggaran_id FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(e)?;
    let padanan = padankan_sub_kegiatan(conn, anggaran_id, isi)?;
    let shs = DaftarShs::muat(conn, tahun_id).map_err(e)?;

    let mut hasil = HasilImporRincian {
        total_file: isi.iter().map(Sub::total).sum(),
        item_file: isi.iter().map(|s| s.semua_item().count()).sum(),
        uji_coba: ruang_kerja::get_uji_coba_aktif(conn, anggaran_id)?.map(|u| u.nama),
        ..Default::default()
    };
    for (sub, (msk_id, indikator)) in isi.iter().zip(padanan) {
        let ada: Option<(i64, f64, bool, bool)> = conn
            .query_row(
                "SELECT ask.id, ask.pagu,
                        EXISTS (SELECT 1 FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ask.id),
                        EXISTS (SELECT 1 FROM rincian_item ri
                                JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
                                JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
                                JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
                                WHERE rr.anggaran_sub_kegiatan_id = ask.id AND (ri.realisasi > 0 OR ri.dikunci = 1))
                 FROM anggaran_sub_kegiatan ask WHERE ask.anggaran_id = ?1 AND ask.master_sub_kegiatan_id = ?2",
                [anggaran_id, msk_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(e)?;
        let ask_id = match ada {
            Some((id, pagu, berisi, terkunci)) => {
                if terkunci {
                    hasil.terkunci.push(sub.kode.clone());
                    continue;
                }
                if berisi {
                    hasil.sudah_berisi.push(sub.kode.clone());
                    if !timpa {
                        continue;
                    }
                    kosongkan_rincian(conn, id).map_err(e)?;
                }
                if (pagu - sub.total()).abs() >= 1.0 {
                    hasil.beda_pagu.push(BedaPagu { kode: sub.kode.clone(), pagu, rincian: sub.total() });
                }
                id
            }
            None => {
                conn.execute(
                    "INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu, keluaran)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![anggaran_id, msk_id, sub.total(), indikator],
                ).map_err(e)?;
                hasil.sub_baru += 1;
                conn.last_insert_rowid()
            }
        };
        tulis_rincian(conn, tahun_id, ask_id, sub, &shs, &mut hasil).map_err(e)?;
        hasil.sub_diisi += 1;
    }
    Ok(hasil)
}

/// Id dan indikator Master Data untuk tiap sub kegiatan di file, urutannya sama.
fn padankan_sub_kegiatan(conn: &Connection, anggaran_id: i64, isi: &[Sub]) -> Result<Vec<(i64, Option<String>)>, String> {
    // Bila ada yang ganda, dahulukan yang sudah dipakai di anggaran
    let katalog = conn
        .prepare("SELECT id, kode, indikator FROM master_sub_kegiatan m WHERE aktif = 1
                  ORDER BY EXISTS (SELECT 1 FROM anggaran_sub_kegiatan a
                                   WHERE a.anggaran_id = ?1 AND a.master_sub_kegiatan_id = m.id) DESC, id")
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok((r.get(0)?, kunci_kode(&r.get::<_, String>(1)?), r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<(i64, String, Option<String>)>>>()
        })
        .map_err(|e| e.to_string())?;
    let mut asing = Vec::new();
    let mut padanan = Vec::new();
    for sub in isi {
        match katalog.iter().find(|k| k.1 == kunci_kode(&sub.kode)) {
            Some((id, _, indikator)) => padanan.push((*id, indikator.clone())),
            None => asing.push(sub.kode.as_str()),
        }
    }
    if !asing.is_empty() {
        return Err(format!(
            "{} kode tidak ada atau nonaktif di Master Data: {}. Impor nomenklatur dulu di Master Data.",
            asing.len(), asing.join(", ")
        ));
    }
    Ok(padanan)
}

fn kosongkan_rincian(conn: &Connection, ask_id: i64) -> rusqlite::Result<()> {
    let rek = "SELECT id FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1";
    let pg = format!("SELECT id FROM rincian_pengelompokan WHERE rincian_rekening_id IN ({rek})");
    let ket = format!("SELECT id FROM rincian_keterangan WHERE rincian_pengelompokan_id IN ({pg})");
    for sql in [
        format!("DELETE FROM rincian_item WHERE rincian_keterangan_id IN ({ket})"),
        format!("DELETE FROM rincian_keterangan WHERE rincian_pengelompokan_id IN ({pg})"),
        format!("DELETE FROM rincian_pengelompokan WHERE rincian_rekening_id IN ({rek})"),
        "DELETE FROM rincian_rekening WHERE anggaran_sub_kegiatan_id = ?1".to_string(),
    ] {
        conn.execute(&sql, [ask_id])?;
    }
    Ok(())
}

fn tulis_rincian(
    conn: &Connection, tahun_id: i64, ask_id: i64, sub: &Sub, shs: &DaftarShs, hasil: &mut HasilImporRincian,
) -> rusqlite::Result<()> {
    let isian = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
    for (i_rek, rek) in sub.rekening.iter().enumerate() {
        conn.execute(
            "INSERT INTO rincian_rekening (anggaran_sub_kegiatan_id, rekening_id, urutan) VALUES (?1, ?2, ?3)",
            params![ask_id, rekening_id(conn, rek, hasil)?, i_rek as i64],
        )?;
        let rr_id = conn.last_insert_rowid();
        for (i_kel, kel) in rek.kelompok.iter().enumerate() {
            conn.execute(
                "INSERT INTO rincian_pengelompokan (rincian_rekening_id, label, sumber_dana_id, urutan)
                 VALUES (?1, ?2, ?3, ?4)",
                params![rr_id, kel.label, sumber_dana_id(conn, tahun_id, &kel.sumber_dana, hasil)?, i_kel as i64],
            )?;
            let rp_id = conn.last_insert_rowid();
            for (i_ket, ket) in kel.keterangan.iter().enumerate() {
                conn.execute(
                    "INSERT INTO rincian_keterangan (rincian_pengelompokan_id, label, urutan) VALUES (?1, ?2, ?3)",
                    params![rp_id, ket.label, i_ket as i64],
                )?;
                let rk_id = conn.last_insert_rowid();
                for (i_item, item) in ket.item.iter().enumerate() {
                    let shs_id = shs.cari(item);
                    let koef = |i: usize| item.koef.get(i).map(|k| k.0);
                    let satuan = |i: usize| item.koef.get(i).map(|k| k.1.as_str());
                    conn.execute(
                        "INSERT INTO rincian_item (rincian_keterangan_id, shs_id, uraian, spesifikasi, volume, satuan,
                            koef2, satuan2, koef3, satuan3, koef4, satuan4, harga, ppn, urutan)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                        params![
                            rk_id, shs_id, item.uraian, isian(&item.spesifikasi), koef(0), satuan(0),
                            koef(1), satuan(1), koef(2), satuan(2), koef(3), satuan(3),
                            item.harga, item.ppn, i_item as i64
                        ],
                    )?;
                    hasil.item_masuk += 1;
                    hasil.item_tertaut_shs += usize::from(shs_id.is_some());
                }
            }
        }
    }
    Ok(())
}

fn rekening_id(conn: &Connection, rek: &Rekening, hasil: &mut HasilImporRincian) -> rusqlite::Result<i64> {
    let ada = conn.query_row("SELECT id FROM rekening WHERE kode = ?1", [&rek.kode], |r| r.get(0)).optional()?;
    if let Some(id) = ada {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO rekening (kode, uraian, level) VALUES (?1, ?2, ?3)",
        params![rek.kode, rek.uraian, rek.kode.split('.').count() as i64],
    )?;
    hasil.rekening_baru.push(rek.kode.clone());
    Ok(conn.last_insert_rowid())
}

/// `Dana Alokasi Umum (DAU)` juga cocok dengan sumber dana berkode atau bernama `DAU`.
fn sumber_dana_id(conn: &Connection, tahun_id: i64, nama: &str, hasil: &mut HasilImporRincian) -> rusqlite::Result<Option<i64>> {
    if nama.is_empty() {
        return Ok(None);
    }
    let singkatan = nama.strip_suffix(')').and_then(|s| s.rsplit_once('(')).map(|(_, s)| s.trim()).unwrap_or(nama);
    let kunci = [nama.to_lowercase(), singkatan.to_lowercase()];
    let daftar = conn
        .prepare("SELECT id, kode, nama FROM sumber_dana WHERE tahun_anggaran_id = ?1 ORDER BY id")?
        .query_map([tahun_id], |r| {
            Ok((r.get(0)?, rapikan(&r.get::<_, String>(1)?).to_lowercase(), rapikan(&r.get::<_, String>(2)?).to_lowercase()))
        })?
        .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?;
    if let Some(d) = daftar.iter().find(|d| kunci.contains(&d.1) || kunci.contains(&d.2)) {
        return Ok(Some(d.0));
    }
    conn.execute(
        "INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (?1, ?2, ?3)",
        params![tahun_id, singkatan, nama],
    )?;
    hasil.sumber_dana_baru.push(nama.to_string());
    Ok(Some(conn.last_insert_rowid()))
}

/// SHS setahun, dicari dari uraian, spesifikasi, satuan, dan harga yang sama persis.
/// File RKA tidak membawa kode SHS, jadi yang tidak persis sama dibiarkan tanpa tautan.
struct DaftarShs(HashMap<(String, String, String, i64), i64>);

impl DaftarShs {
    fn kunci(uraian: &str, spesifikasi: &str, satuan: &str, harga: f64) -> (String, String, String, i64) {
        let teks = |s: &str| s.split_whitespace().collect::<String>().to_lowercase();
        let spesifikasi = teks(spesifikasi);
        let spesifikasi = if spesifikasi == "-" { String::new() } else { spesifikasi };
        (teks(uraian), spesifikasi, teks(satuan), (harga * 100.0).round() as i64)
    }

    fn muat(conn: &Connection, tahun_id: i64) -> rusqlite::Result<Self> {
        let mut peta = HashMap::new();
        // SHS resmi didahulukan
        let mut stmt = conn.prepare(
            "SELECT id, uraian, COALESCE(spesifikasi, ''), satuan, harga FROM shs
             WHERE tahun_anggaran_id = ?1 ORDER BY sumber = 'resmi' DESC, id")?;
        let mut baris = stmt.query([tahun_id])?;
        while let Some(r) = baris.next()? {
            let kunci = Self::kunci(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get(4)?);
            peta.entry(kunci).or_insert(r.get(0)?);
        }
        Ok(Self(peta))
    }

    fn cari(&self, item: &Item) -> Option<i64> {
        let calon: HashSet<i64> = item.koef.iter()
            .filter_map(|k| self.0.get(&Self::kunci(&item.uraian, &item.spesifikasi, &k.1, item.harga)).copied())
            .collect();
        if calon.len() == 1 { calon.into_iter().next() } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "\
kode_sub_kegiatan,kode_rekening,uraian_rekening,no_kelompok,kelompok,sumber_dana,no_keterangan,keterangan,uraian,spesifikasi,koef1,satuan1,koef2,satuan2,harga,ppn_persen,jumlah
1.01.01.2.01.0001,5.1.01,Gaji,1,Gaji,Dana Contoh (DC),1,Gaji Pokok,,,1,Tahun,,,5000,0,5000
1.01.01.2.01.0001,5.1.02,ATK,1,ATK,Pajak Contoh,1,ATK,Kertas,-,2,Rim,,,100,0,200
1.01.01.2.01.0001,5.1.02,ATK,2,ATK,Pajak Contoh,1,ATK,Pena,Biru,\"2,5\",Kotak,,,100,10,275
1.01.01.2.01.0002,5.1.02,ATK,1,Honor,Pajak Contoh,1,Honor,Pelatih,,3,Orang / Hari,10,Kali,200,0,6000
";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '1.01.01', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, '1.01.01.2.01', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian, indikator) VALUES
                (1, 1, '1.01.01.2.01.0001', 'A', 'Jumlah A'), (2, 1, '1.01.01.2.01.0002', 'B', NULL);
            INSERT INTO sumber_dana (tahun_anggaran_id, kode, nama) VALUES (1, 'DC', 'DC');
            INSERT INTO shs (id, tahun_anggaran_id, sumber, kode, uraian, satuan, harga) VALUES
                (7, 1, 'resmi', 'K', 'KERTAS', 'Rim', 100), (8, 1, 'resmi', 'P', 'Pena', 'Kotak', 999);
        ").unwrap();
        conn
    }

    fn jalankan(conn: &Connection, csv: &str, timpa: bool) -> Result<HasilImporRincian, String> {
        impor_isi(conn, 1, &baca_csv(csv)?, "uji.csv", timpa)
    }

    fn hitung(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn rincian_masuk_utuh_dan_terekam() {
        let conn = db();
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.sub_baru, h.sub_diisi, h.item_masuk, h.item_file), (2, 2, 4, 4));
        assert_eq!(h.total_file, 11_475.0);
        assert!(h.beda_pagu.is_empty());
        assert_eq!(h.rekening_baru, ["5.1.01", "5.1.02"]);
        assert_eq!(h.sumber_dana_baru, ["Pajak Contoh"]);
        assert_eq!(h.item_tertaut_shs, 1);

        let isi = ruang_kerja::baca_isi(&conn, 1).unwrap();
        let a = &isi.sub_kegiatan[0];
        assert_eq!((a.pagu, a.total_rincian, a.keluaran.as_deref()), (5475.0, 5475.0, Some("Jumlah A")));
        assert_eq!(a.rekening[0].pengelompokan[0].keterangan[0].item[0].uraian, "Gaji Pokok");
        // Dua kelompok berlabel sama tetap terpisah karena nomornya berbeda
        assert_eq!(a.rekening[1].pengelompokan.len(), 2);
        assert_eq!(a.rekening[1].pengelompokan[0].keterangan[0].item[0].shs_id, Some(7));
        let pelatih = &isi.sub_kegiatan[1].rekening[0].pengelompokan[0].keterangan[0].item[0];
        assert_eq!((pelatih.volume, pelatih.koef2, pelatih.total()), (3.0, Some(10.0), 6000.0));
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM rekam WHERE pesan = 'Impor rincian uji.csv'"), 1);
    }

    #[test]
    fn pagu_yang_ada_dibiarkan_dan_dilaporkan_bila_berbeda() {
        let conn = db();
        conn.execute_batch("INSERT INTO anggaran_sub_kegiatan (anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 5475), (1, 2, 1);").unwrap();
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.sub_baru, h.sub_diisi, h.beda_pagu.len()), (0, 2, 1));
        assert_eq!((h.beda_pagu[0].pagu, h.beda_pagu[0].rincian), (1.0, 6000.0));
        assert_eq!(hitung(&conn, "SELECT CAST(pagu AS INTEGER) FROM anggaran_sub_kegiatan WHERE master_sub_kegiatan_id = 2"), 1);
    }

    #[test]
    fn rincian_lama_hanya_diganti_bila_diminta_dan_realisasi_aman() {
        let conn = db();
        jalankan(&conn, CSV, false).unwrap();
        conn.execute("UPDATE rincian_item SET harga = 1 WHERE uraian IN ('Pena', 'Pelatih')", []).unwrap();
        let h = jalankan(&conn, CSV, false).unwrap();
        assert_eq!((h.sub_diisi, h.sudah_berisi.len()), (0, 2));

        conn.execute("UPDATE rincian_item SET realisasi = 1 WHERE uraian = 'Pena'", []).unwrap();
        let h = jalankan(&conn, CSV, true).unwrap();
        assert_eq!((h.sub_diisi, h.terkunci.as_slice()), (1, ["1.01.01.2.01.0001".to_string()].as_slice()));
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM rincian_item"), 4);
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM rincian_item WHERE harga = 1"), 1);
    }

    #[test]
    fn file_yang_salah_membatalkan_semuanya() {
        let conn = db();
        let asing = CSV.replace("1.01.01.2.01.0002", "9.99.99.2.01.0001");
        assert!(jalankan(&conn, &asing, false).unwrap_err().contains("9.99.99.2.01.0001"));
        let salah = CSV.replace("0,6000", "0,6100");
        assert!(jalankan(&conn, &salah, false).unwrap_err().contains("baris 5"));
        assert!(baca_csv("kode_sub_kegiatan,harga\n1,2\n").unwrap_err().contains("kode_rekening"));
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM anggaran_sub_kegiatan"), 0);
        assert_eq!(hitung(&conn, "SELECT COUNT(*) FROM rekam"), 0);
    }
}
