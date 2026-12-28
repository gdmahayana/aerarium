//! Ancer-ancer pagu: batas dari Bapeda per uraian belanja (mis. "Alat Tulis Kantor"), yang
//! dibagi perencana ke beberapa sub kegiatan. Item rincian ditandai memakai ancer-ancer mana,
//! sehingga terlihat berapa persen yang terpakai dan di sub kegiatan apa.
//!
//! Angka Bapeda dibiarkan seperti aslinya. Pergeseran antar baris, misalnya dari ATK ke kertas,
//! terbaca dari belanja yang diinput. Yang harus tepat adalah totalnya. Hanya sub kegiatan yang
//! dipilih perencana yang dihitung; penanda di sub lain tetap tersimpan tetapi tidak dibaca.
//!
//! Opsional, dan hanya untuk tahap awal sebelum RKA. Penandanya disimpan di tabel sendiri
//! berdasarkan id item, jadi tidak pernah masuk ke rekam, uji coba, atau tag resmi.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use super::nama_tahun::{uraian, TAHUN_ANGGARAN};

type Hasil<T> = Result<T, String>;

fn s(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Debug, Serialize)]
pub struct AncerAncer {
    pub id: i64,
    pub kelompok: Option<String>,
    pub uraian: String,
    pub pagu: f64,
}

/// Hasil baca tempelan. `total` dari baris jumlah, kalau ikut disalin.
#[derive(Debug, Serialize)]
pub struct Tempelan {
    pub baris: Vec<BarisAncer>,
    pub total: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarisAncer {
    pub kelompok: Option<String>,
    pub uraian: String,
    pub pagu: f64,
}

#[derive(Debug, Serialize)]
pub struct ItemBelanja {
    pub id: i64,
    pub uraian: String,
    pub jumlah: f64,
    pub ancer_id: Option<i64>,
}

/// Satu rekening di satu sub kegiatan beserta itemnya.
#[derive(Debug, Serialize)]
pub struct Belanja {
    pub rincian_rekening_id: i64,
    pub sub_id: i64,
    pub sub_kode: String,
    pub sub_uraian: String,
    pub rekening_kode: String,
    pub rekening_uraian: String,
    pub item: Vec<ItemBelanja>,
}

#[derive(Debug, Serialize)]
pub struct SubAncer {
    pub id: i64,
    pub master_id: i64,
    pub kode: String,
    pub uraian: String,
    pub program_kode: String,
    pub program_uraian: String,
    pub ikut: bool,
}

#[derive(Debug, Serialize)]
pub struct DaftarAncer {
    /// Belum masuk RKA, jadi ancer-ancer masih boleh dipakai
    pub tahap_awal: bool,
    pub pakai: bool,
    /// Total yang diberikan Bapeda; None kalau belum diisi
    pub total: Option<f64>,
    pub ancer: Vec<AncerAncer>,
    pub sub: Vec<SubAncer>,
    /// Hanya dari sub kegiatan yang ikut
    pub belanja: Vec<Belanja>,
}

fn keadaan(conn: &Connection, anggaran_id: i64) -> Hasil<(bool, bool)> {
    conn.query_row(
        "SELECT a.tahap IN ('bebas','ppas') AND NOT EXISTS(SELECT 1 FROM penetapan p WHERE p.anggaran_id = a.id),
                a.pakai_ancer_ancer
         FROM anggaran a WHERE a.id = ?1",
        [anggaran_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(s)
}

fn wajib_tahap_awal(conn: &Connection, anggaran_id: i64) -> Hasil<()> {
    if keadaan(conn, anggaran_id)?.0 {
        Ok(())
    } else {
        Err("Ancer-ancer hanya dipakai sebelum tahap RKA".into())
    }
}

fn anggaran_dari_ancer(conn: &Connection, id: i64) -> Hasil<i64> {
    conn.query_row("SELECT anggaran_id FROM ancer_ancer WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|_| "Ancer-ancer tidak ditemukan".into())
}

/// Semua sub kegiatan di anggaran ini. Yang belum pernah dipilih mengikuti bawaan: program
/// penunjang (kode x.xx.01), atau semuanya kalau tidak ada program penunjang.
fn daftar_sub(conn: &Connection, anggaran_id: i64) -> Hasil<Vec<SubAncer>> {
    let baris: Vec<(SubAncer, Option<bool>)> = conn
        .prepare(
            &format!("SELECT ask.id, m.id, m.kode, {}, p.kode, {}, s.ikut
             FROM anggaran_sub_kegiatan ask
             JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
             JOIN master_kegiatan k ON k.id = m.master_kegiatan_id
             JOIN master_program p ON p.id = k.master_program_id
             LEFT JOIN ancer_ancer_sub s ON s.anggaran_id = ask.anggaran_id AND s.master_sub_kegiatan_id = m.id
             WHERE ask.anggaran_id = ?1 ORDER BY m.kode",
             uraian("master_sub_kegiatan", "m", TAHUN_ANGGARAN), uraian("master_program", "p", TAHUN_ANGGARAN)),
        )
        .map_err(s)?
        .query_map([anggaran_id], |r| {
            Ok((
                SubAncer {
                    id: r.get(0)?,
                    master_id: r.get(1)?,
                    kode: r.get(2)?,
                    uraian: r.get(3)?,
                    program_kode: r.get(4)?,
                    program_uraian: r.get(5)?,
                    ikut: false,
                },
                r.get(6)?,
            ))
        })
        .map_err(s)?
        .collect::<Result<_, _>>()
        .map_err(s)?;
    let penunjang = |b: &SubAncer| b.kode.split('.').nth(2) == Some("01");
    let ada_penunjang = baris.iter().any(|(b, _)| penunjang(b));
    Ok(baris
        .into_iter()
        .map(|(b, pilihan)| SubAncer { ikut: pilihan.unwrap_or(!ada_penunjang || penunjang(&b)), ..b })
        .collect())
}

/// Simpan pilihan sub kegiatan. `master_ids` yang ikut; selebihnya di anggaran ini tidak ikut.
pub fn set_sub(conn: &Connection, anggaran_id: i64, master_ids: &[i64]) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_id)?;
    let tx = conn.unchecked_transaction().map_err(s)?;
    for b in daftar_sub(&tx, anggaran_id)? {
        tx.execute(
            "INSERT INTO ancer_ancer_sub (anggaran_id, master_sub_kegiatan_id, ikut) VALUES (?1, ?2, ?3)
             ON CONFLICT(anggaran_id, master_sub_kegiatan_id) DO UPDATE SET ikut = excluded.ikut",
            params![anggaran_id, b.master_id, master_ids.contains(&b.master_id)],
        )
        .map_err(s)?;
    }
    tx.commit().map_err(s)
}

pub fn get(conn: &Connection, anggaran_id: i64) -> Hasil<DaftarAncer> {
    let (tahap_awal, pakai) = keadaan(conn, anggaran_id)?;
    let total = conn
        .query_row("SELECT total_ancer_ancer FROM anggaran WHERE id = ?1", [anggaran_id], |r| r.get(0))
        .map_err(s)?;
    let ancer = conn
        .prepare("SELECT id, kelompok, uraian, pagu FROM ancer_ancer WHERE anggaran_id = ?1 ORDER BY urutan, id")
        .map_err(s)?
        .query_map([anggaran_id], |r| {
            Ok(AncerAncer { id: r.get(0)?, kelompok: r.get(1)?, uraian: r.get(2)?, pagu: r.get(3)? })
        })
        .map_err(s)?
        .collect::<Result<_, _>>()
        .map_err(s)?;

    let sub = daftar_sub(conn, anggaran_id)?;
    let ikut: HashSet<i64> = sub.iter().filter(|b| b.ikut).map(|b| b.id).collect();
    let mut stmt = conn
        .prepare(
            &format!("SELECT rr.id, ask.id, m.kode, {}, r.kode, {}, ri.id, ri.uraian,
                    ri.volume * COALESCE(ri.koef2, 1) * COALESCE(ri.koef3, 1) * COALESCE(ri.koef4, 1)
                        * ri.harga * (1 + ri.ppn / 100.0),
                    ai.ancer_ancer_id
             FROM rincian_item ri
             JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
             JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
             JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
             JOIN rekening r ON r.id = rr.rekening_id
             JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
             JOIN master_sub_kegiatan m ON m.id = ask.master_sub_kegiatan_id
             LEFT JOIN ancer_ancer_item ai ON ai.item_id = ri.id
             WHERE ask.anggaran_id = ?1
             ORDER BY r.kode, m.kode, rr.id, rp.urutan, rp.id, rk.urutan, rk.id, ri.urutan, ri.id",
             uraian("master_sub_kegiatan", "m", TAHUN_ANGGARAN), uraian("rekening", "r", TAHUN_ANGGARAN)),
        )
        .map_err(s)?;
    let mut rows = stmt.query([anggaran_id]).map_err(s)?;
    let mut belanja: Vec<Belanja> = Vec::new();
    while let Some(r) = rows.next().map_err(s)? {
        let rr: i64 = r.get(0).map_err(s)?;
        let sub_id: i64 = r.get(1).map_err(s)?;
        if !ikut.contains(&sub_id) {
            continue;
        }
        if belanja.last().map(|b| b.rincian_rekening_id) != Some(rr) {
            belanja.push(Belanja {
                rincian_rekening_id: rr,
                sub_id,
                sub_kode: r.get(2).map_err(s)?,
                sub_uraian: r.get(3).map_err(s)?,
                rekening_kode: r.get(4).map_err(s)?,
                rekening_uraian: r.get(5).map_err(s)?,
                item: Vec::new(),
            });
        }
        belanja.last_mut().unwrap().item.push(ItemBelanja {
            id: r.get(6).map_err(s)?,
            uraian: r.get(7).map_err(s)?,
            jumlah: r.get(8).map_err(s)?,
            ancer_id: r.get(9).map_err(s)?,
        });
    }
    Ok(DaftarAncer { tahap_awal, pakai, total, ancer, sub, belanja })
}

/// Mematikan hanya menyembunyikan: daftar dan penandanya tetap ada saat dinyalakan lagi.
pub fn set_pakai(conn: &Connection, anggaran_id: i64, pakai: bool) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_id)?;
    conn.execute("UPDATE anggaran SET pakai_ancer_ancer = ?2 WHERE id = ?1", params![anggaran_id, pakai]).map_err(s)?;
    Ok(())
}

fn bersih(b: &BarisAncer) -> Hasil<(Option<&str>, &str)> {
    let uraian = b.uraian.trim();
    if uraian.is_empty() {
        return Err("Uraian ancer-ancer belum diisi".into());
    }
    Ok((b.kelompok.as_deref().map(str::trim).filter(|k| !k.is_empty()), uraian))
}

pub fn tambah(conn: &Connection, anggaran_id: i64, baris: &[BarisAncer]) -> Hasil<usize> {
    wajib_tahap_awal(conn, anggaran_id)?;
    let tx = conn.unchecked_transaction().map_err(s)?;
    for b in baris {
        let (kelompok, uraian) = bersih(b)?;
        tx.execute(
            "INSERT INTO ancer_ancer (anggaran_id, kelompok, uraian, pagu, urutan)
             VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(urutan), 0) + 1 FROM ancer_ancer WHERE anggaran_id = ?1))",
            params![anggaran_id, kelompok, uraian, b.pagu],
        )
        .map_err(s)?;
    }
    tx.commit().map_err(s)?;
    Ok(baris.len())
}

/// Simpan daftar dari Bapeda beserta totalnya. Tanpa baris jumlah, totalnya jumlah semua baris.
/// Daftar susulan menambah total yang sudah ada.
pub fn tempel(conn: &Connection, anggaran_id: i64, baris: &[BarisAncer], total: Option<f64>) -> Hasil<usize> {
    let lama = get(conn, anggaran_id)?;
    let n = tambah(conn, anggaran_id, baris)?;
    let baru = total.unwrap_or_else(|| baris.iter().map(|b| b.pagu).sum());
    if lama.ancer.is_empty() {
        set_total(conn, anggaran_id, Some(baru))?;
    } else if let Some(t) = lama.total {
        set_total(conn, anggaran_id, Some(t + baru))?;
    }
    Ok(n)
}

pub fn set_total(conn: &Connection, anggaran_id: i64, total: Option<f64>) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_id)?;
    conn.execute("UPDATE anggaran SET total_ancer_ancer = ?2 WHERE id = ?1", params![anggaran_id, total]).map_err(s)?;
    Ok(())
}

/// Untuk membetulkan salah ketik, bukan untuk mencatat pergeseran.
pub fn ubah(conn: &Connection, id: i64, baris: &BarisAncer) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_dari_ancer(conn, id)?)?;
    let (kelompok, uraian) = bersih(baris)?;
    conn.execute(
        "UPDATE ancer_ancer SET kelompok = ?2, uraian = ?3, pagu = ?4 WHERE id = ?1",
        params![id, kelompok, uraian, baris.pagu],
    )
    .map_err(s)?;
    Ok(())
}

/// Penandanya ikut terhapus, item rinciannya tidak.
pub fn hapus(conn: &Connection, id: i64) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_dari_ancer(conn, id)?)?;
    conn.execute("DELETE FROM ancer_ancer WHERE id = ?1", [id]).map_err(s)?;
    Ok(())
}

/// `ancer_id` None melepas penandanya. Item hanya memakai satu ancer-ancer.
pub fn tandai(conn: &Connection, anggaran_id: i64, item_ids: &[i64], ancer_id: Option<i64>) -> Hasil<()> {
    wajib_tahap_awal(conn, anggaran_id)?;
    if let Some(id) = ancer_id {
        if anggaran_dari_ancer(conn, id)? != anggaran_id {
            return Err("Ancer-ancer itu milik tahun anggaran lain".into());
        }
    }
    let tx = conn.unchecked_transaction().map_err(s)?;
    for item in item_ids {
        match ancer_id {
            Some(id) => tx.execute(
                "INSERT INTO ancer_ancer_item (item_id, ancer_ancer_id) VALUES (?1, ?2)
                 ON CONFLICT(item_id) DO UPDATE SET ancer_ancer_id = excluded.ancer_ancer_id",
                [*item, id],
            ),
            None => tx.execute("DELETE FROM ancer_ancer_item WHERE item_id = ?1", [item]),
        }
        .map_err(s)?;
    }
    tx.commit().map_err(s)
}

/// Item baru ikut ancer-ancer rekening yang sama di sub kegiatan yang terkena, asalkan semuanya
/// memakai satu ancer-ancer. Kalau berbeda-beda, dibiarkan untuk ditandai sendiri.
pub fn ikutkan_item_baru(conn: &Connection, item_id: i64) -> Hasil<()> {
    let anggaran_id: i64 = conn
        .query_row(
            "SELECT ask.anggaran_id
             FROM rincian_item ri
             JOIN rincian_keterangan rk ON rk.id = ri.rincian_keterangan_id
             JOIN rincian_pengelompokan rp ON rp.id = rk.rincian_pengelompokan_id
             JOIN rincian_rekening rr ON rr.id = rp.rincian_rekening_id
             JOIN anggaran_sub_kegiatan ask ON ask.id = rr.anggaran_sub_kegiatan_id
             WHERE ri.id = ?1",
            [item_id],
            |r| r.get(0),
        )
        .map_err(s)?;
    if keadaan(conn, anggaran_id)? != (true, true) {
        return Ok(());
    }
    let belanja = get(conn, anggaran_id)?.belanja;
    let Some(baru) = belanja.iter().find(|b| b.item.iter().any(|i| i.id == item_id)) else {
        return Ok(());
    };
    let dipakai: HashSet<i64> = belanja
        .iter()
        .filter(|b| b.rekening_kode == baru.rekening_kode)
        .flat_map(|b| b.item.iter().filter_map(|i| i.ancer_id))
        .collect();
    if let (1, Some(id)) = (dipakai.len(), dipakai.iter().next()) {
        tandai(conn, anggaran_id, &[item_id], Some(*id))?;
    }
    Ok(())
}

// ── Tempelan dari spreadsheet ────────────────────────────────────────────────

/// "1,234,567,890", "1.234.567.890,50", "Rp 5.000", dan "(50,000)" sebagai minus.
pub(super) fn baca_nominal(teks: &str) -> Option<f64> {
    let t = teks.trim().trim_start_matches("Rp").trim_start_matches('.').trim();
    let minus = t.starts_with('(') && t.ends_with(')') || t.starts_with('-');
    let t = t.trim_matches(|c| c == '(' || c == ')' || c == '-').trim();
    if !t.starts_with(|c: char| c.is_ascii_digit()) || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let angka = |s: &str| s.replace(['.', ','], "");
    let nilai = match t.rfind(['.', ',']) {
        None => t.to_string(),
        Some(i) => {
            let tanda = &t[i..i + 1];
            let dua_tanda = t.contains('.') && t.contains(',');
            // Satu tanda yang diikuti tepat tiga angka adalah pemisah ribuan
            if t.matches(tanda).count() == 1 && (dua_tanda || t.len() - i - 1 != 3) {
                format!("{}.{}", angka(&t[..i]), angka(&t[i + 1..]))
            } else {
                angka(t)
            }
        }
    };
    nilai.parse::<f64>().ok().map(|n| if minus { -n } else { n })
}

/// Baca baris yang disalin dari spreadsheet Bapeda. Nominalnya kolom angka terakhir dan
/// uraiannya teks terdekat di kirinya; baris tanpa nominal menjadi nama kelompok.
pub fn baca_tempelan(teks: &str) -> Hasil<Tempelan> {
    let mut hasil = Vec::new();
    let mut total = None;
    let mut kelompok: Option<String> = None;
    let mut pembaca =
        csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(b'\t').from_reader(teks.as_bytes());
    for rekaman in pembaca.records() {
        let rekaman = rekaman.map_err(|e| format!("Tempelan tidak bisa dibaca: {e}"))?;
        let mut sel: Vec<String> =
            rekaman.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|c| !c.is_empty()).collect();
        // Tanpa kolom, misalnya disalin dari pesan: nominalnya kata terakhir
        if let [satu] = sel.as_slice() {
            if let Some((kiri, kanan)) = satu.clone().rsplit_once(' ') {
                // Angka empat digit tanpa pemisah lebih mungkin tahun daripada nominal
                let nominal = kanan.contains(['.', ',']) || kanan.len() > 4;
                if nominal && baca_nominal(kanan).is_some() {
                    let kiri = kiri.trim_end_matches("Rp").trim_end_matches([' ', ':', '=']).to_string();
                    sel = vec![kiri, kanan.to_string()];
                }
            }
        }
        if sel.iter().any(|c| c.eq_ignore_ascii_case("uraian")) {
            // Yang di atas kepala tabel hanya judul, misalnya "Rancangan Akhir Renja 2027"
            hasil.clear();
            kelompok = None;
            continue;
        }
        let nominal = sel.iter().rposition(|c| baca_nominal(c).is_some());
        let uraian = nominal.and_then(|i| sel[..i].iter().rfind(|c| baca_nominal(c).is_none()));
        match (nominal, uraian) {
            (Some(i), Some(u)) => {
                let kecil = u.to_lowercase();
                if kecil.starts_with("jumlah") || kecil.starts_with("total") {
                    // Jumlah per kelompok ditimpa jumlah keseluruhan di bawahnya
                    total = baca_nominal(&sel[i]);
                    continue;
                }
                // Ada baris lagi sesudah jumlah, jadi itu baru jumlah per kelompok
                total = None;
                hasil.push(BarisAncer {
                    kelompok: kelompok.clone(),
                    uraian: u.clone(),
                    pagu: baca_nominal(&sel[i]).unwrap_or_default(),
                });
            }
            _ => {
                if let Some(t) = sel.iter().rfind(|c| baca_nominal(c).is_none()) {
                    kelompok = Some(t.trim_end_matches([' ', ':']).to_string());
                }
            }
        }
    }
    if hasil.is_empty() {
        return Err("Tidak ada baris yang berisi uraian dan nominal".into());
    }
    Ok(Tempelan { baris: hasil, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominal_spreadsheet_terbaca() {
        for (teks, nilai) in [
            ("1,234,567", Some(1_234_567.0)), ("1.234.567,50", Some(1_234_567.5)), ("Rp 5.000", Some(5000.0)),
            ("(50,000)", Some(-50_000.0)), ("7500", Some(7500.0)), ("1250.5", Some(1250.5)),
            ("GAJI PNS (14 Bulan)", None), ("", None), ("5.1.02a", None),
        ] {
            assert_eq!(baca_nominal(teks), nilai, "{teks}");
        }
    }

    #[test]
    fn tempelan_bapeda_dibaca_beserta_kelompoknya() {
        let teks = "Belanja Renja 2099\n\nNO\tURAIAN\tANCER-ANCER PAGU\tKETERANGAN\n\tGaji dan Tunjangan :\t\n\
            1\tGAJI PNS (14 Bulan)\t2,000,000\t\n\tBelanja Operasional :\t\n2\tAlat Tulis Kantor\t16,000\tcatatan\n\
            3\t\"Alat/Bahan Lainnya\n- Sesajen\"\t30,000\n\tJUMLAH TOTAL\t2,046,000\n";
        let b = |k: &str, u: &str, pagu| BarisAncer { kelompok: Some(k.into()), uraian: u.into(), pagu };
        let t = baca_tempelan(teks).unwrap();
        assert_eq!(t.total, Some(2_046_000.0));
        assert_eq!(t.baris, vec![
            b("Gaji dan Tunjangan", "GAJI PNS (14 Bulan)", 2_000_000.0),
            b("Belanja Operasional", "Alat Tulis Kantor", 16_000.0),
            b("Belanja Operasional", "Alat/Bahan Lainnya - Sesajen", 30_000.0),
        ]);
        assert_eq!(baca_tempelan("Benda Pos: Rp 5.000.000").unwrap().baris[0].uraian, "Benda Pos");
        assert_eq!(baca_tempelan("A\t5,000\nJumlah\t5,000\nB\t6,000").unwrap().total, None);
        assert!(baca_tempelan("Renja Tahun 2099").is_err());
        assert!(baca_tempelan("tanpa angka").is_err());
    }
}
