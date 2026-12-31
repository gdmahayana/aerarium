//! Ekspor untuk Displan: satu berkas JSON berisi satu DPA, anggaran kas 12 bulan, dan realisasi
//! satu bulan. Berkasnya diunggah sendiri oleh perencana; Aerarium tidak terhubung ke Displan.
//! Formatnya di `docs/ekspor-displan.md`.
//!
//! Displan menolak seluruh berkas bila angkanya tidak cocok, jadi semua syaratnya diperiksa di
//! sini lebih dulu. Item belanja dan data pegawai tidak pernah ikut.

use std::collections::{BTreeMap, HashSet};

use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Number, Value};

use super::anggaran::get_penetapan_by_id;
use super::anggaran_kas::{self, AnggaranKas};
use super::nomenklatur::kunci_kode;
use super::realisasi::BULAN;

type Hasil<T> = Result<T, String>;

const FORMAT: &str = "aerarium-displan";
const VERSI: i64 = 1;

fn e(x: impl ToString) -> String {
    x.to_string()
}

/// Nominal dalam sen, supaya penjumlahannya tepat
type Sen = i64;

fn sen(n: f64) -> Sen {
    (n * 100.0).round() as Sen
}

/// Rupiah bulat ditulis tanpa desimal
fn angka(n: Sen) -> Value {
    if n % 100 == 0 {
        return json!(n / 100);
    }
    Number::from_f64(n as f64 / 100.0).map_or(Value::Null, Value::Number)
}

fn rupiah(n: Sen) -> String {
    let utuh = (n.abs() / 100).to_string();
    let ribuan: Vec<&str> = utuh.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    let desimal = if n % 100 == 0 { String::new() } else { format!(",{:02}", n.abs() % 100) };
    format!("{}Rp {}{desimal}", if n < 0 { "-" } else { "" }, ribuan.join("."))
}

/// Kode sub kegiatan menurut Displan dan SIPD, mis. 2.13.01.2.01.0006. Master data lama bisa
/// tanpa nol di depan.
fn kode_baku(kode: &str) -> Hasil<String> {
    const LEBAR: [usize; 6] = [1, 2, 2, 1, 2, 4];
    let kunci = kunci_kode(kode);
    let ruas: Vec<&str> = kunci.split('.').collect();
    let sah = ruas.len() == LEBAR.len()
        && ruas.iter().zip(LEBAR).all(|(r, l)| !r.is_empty() && r.len() <= l && r.bytes().all(|b| b.is_ascii_digit()));
    if !sah {
        return Err(format!("Kode sub kegiatan {kode} tidak lengkap. Contoh yang benar: 2.13.01.2.01.0006. Perbaiki di Master Data."));
    }
    Ok(ruas.iter().zip(LEBAR).map(|(r, l)| format!("{r:0>l$}")).collect::<Vec<_>>().join("."))
}

/// Beberapa contoh cukup untuk menemukan masalahnya
fn ringkas(masalah: &[String]) -> String {
    let contoh = masalah.iter().take(3).cloned().collect::<Vec<_>>().join("; ");
    match masalah.len().saturating_sub(3) {
        0 => contoh,
        sisa => format!("{contoh}; dan {sisa} lainnya"),
    }
}

// ── Susun ────────────────────────────────────────────────────────────────────

struct Rekening {
    kode: String,
    uraian: String,
    pagu: Sen,
    bulan: [Sen; 12],
}

struct Sub {
    kode: String,
    uraian: String,
    rekening: Vec<Rekening>,
}

impl Sub {
    fn pagu(&self) -> Sen {
        self.rekening.iter().map(|r| r.pagu).sum()
    }
}

fn susun_kas(kas: AnggaranKas) -> Hasil<Vec<Sub>> {
    let (mut hasil, mut beda, mut pernah) = (Vec::new(), Vec::new(), HashSet::new());
    for s in kas.sub {
        let mut rekening = Vec::new();
        for b in s.rekening {
            let (pagu, bulan) = (sen(b.anggaran), b.bulan.map(sen));
            let terbagi: Sen = bulan.iter().sum();
            // Tinggal di anggaran kas yang pernah dicatat, sudah tidak ada di DPA maupun rencana
            if pagu == 0 && terbagi == 0 {
                continue;
            }
            if pagu != terbagi {
                beda.push(format!("{} di {} (pagu {}, 12 bulan {})", b.kode, s.kode, rupiah(pagu), rupiah(terbagi)));
            }
            rekening.push(Rekening { kode: b.kode, uraian: b.uraian, pagu, bulan });
        }
        if rekening.is_empty() {
            continue;
        }
        let kode = kode_baku(&s.kode)?;
        if !pernah.insert(kode.clone()) {
            return Err(format!("Sub kegiatan {kode} muncul lebih dari sekali. Perbaiki kodenya di Master Data."));
        }
        hasil.push(Sub { kode, uraian: s.uraian, rekening });
    }
    if !beda.is_empty() {
        return Err(format!(
            "Jumlah 12 bulan belum sama dengan pagu {} di {} rekening: {}. Sesuaikan dulu di Anggaran Kas.",
            kas.dasar.nama, beda.len(), ringkas(&beda),
        ));
    }
    if hasil.is_empty() {
        return Err(format!("{} belum berisi anggaran", kas.dasar.nama));
    }
    Ok(hasil)
}

#[derive(Default)]
struct Realisasi {
    pagu: Sen,
    bulan_ini: Sen,
    sd: Sen,
}

fn baca_realisasi(conn: &Connection, anggaran_id: i64, bulan: usize) -> Hasil<BTreeMap<(String, String), Realisasi>> {
    conn.prepare(
        "SELECT kode_sub_kegiatan, kode_rekening, pagu, nominal, sd_lalu FROM realisasi_rekening
         WHERE anggaran_id = ?1 AND bulan = ?2",
    )
    .and_then(|mut s| {
        s.query_map(params![anggaran_id, bulan as i64], |r| {
            let kunci = (kunci_kode(&r.get::<_, String>(0)?), kunci_kode(&r.get::<_, String>(1)?));
            let (bulan_ini, sd_lalu): (f64, f64) = (r.get(3)?, r.get(4)?);
            Ok((kunci, Realisasi { pagu: sen(r.get(2)?), bulan_ini: sen(bulan_ini), sd: sen(sd_lalu + bulan_ini) }))
        })?
        .collect()
    })
    .map_err(e)
}

#[derive(Serialize)]
struct Detail {
    kode: String,
    uraian: String,
    level: &'static str,
    parent_kode: Option<String>,
    pagu: Value,
    realisasi_bulan_ini: Value,
    realisasi_sd_bulan_ini: Value,
    sisa: Value,
}

fn susun_detail(conn: &Connection, anggaran_id: i64, bulan: usize, nama_dpa: &str, sub: &[Sub]) -> Hasil<Vec<Detail>> {
    let nama_bulan = *BULAN.get(bulan.wrapping_sub(1)).ok_or("Bulan tidak dikenal")?;
    let mut lpj = baca_realisasi(conn, anggaran_id, bulan)?;
    if lpj.is_empty() {
        return Err(format!("Laporan realisasi {nama_bulan} belum diunggah"));
    }
    let (mut hasil, mut beda, mut minus, mut lebih) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for s in sub {
        let letak = hasil.len();
        let (mut bulan_ini, mut sd) = (0, 0);
        for r in &s.rekening {
            let n = lpj.remove(&(kunci_kode(&s.kode), kunci_kode(&r.kode))).unwrap_or_default();
            let tempat = format!("{} di {}", r.kode, s.kode);
            // Pagu di Aerarium dibulatkan ke rupiah, sedangkan laporan bisa memuat sen
            if (n.pagu - r.pagu).abs() >= 100 {
                beda.push(format!("{tempat} ({nama_dpa} {}, laporan {})", rupiah(r.pagu), rupiah(n.pagu)));
            } else if n.sd < 0 {
                // Koreksi di bulan ini boleh minus, asalkan jumlah sejak Januari tidak
                minus.push(format!("{tempat} ({})", rupiah(n.sd)));
            } else if n.sd > r.pagu {
                lebih.push(format!("{tempat} (pagu {}, realisasi {})", rupiah(r.pagu), rupiah(n.sd)));
            }
            bulan_ini += n.bulan_ini;
            sd += n.sd;
            hasil.push(Detail {
                kode: r.kode.clone(), uraian: r.uraian.clone(), level: "rekening", parent_kode: Some(s.kode.clone()),
                pagu: angka(r.pagu), realisasi_bulan_ini: angka(n.bulan_ini), realisasi_sd_bulan_ini: angka(n.sd), sisa: angka(r.pagu - n.sd),
            });
        }
        hasil.insert(letak, Detail {
            kode: s.kode.clone(), uraian: s.uraian.clone(), level: "sub_kegiatan", parent_kode: None,
            pagu: angka(s.pagu()), realisasi_bulan_ini: angka(bulan_ini), realisasi_sd_bulan_ini: angka(sd), sisa: angka(s.pagu() - sd),
        });
    }
    // Yang tersisa ada di laporan tetapi tidak ada di DPA
    beda.extend(
        lpj.iter()
            .filter(|(_, n)| n.pagu != 0 || n.bulan_ini != 0 || n.sd != 0)
            .map(|((s, r), n)| format!("{r} di {s} (tidak ada di {nama_dpa}, laporan {})", rupiah(n.pagu))),
    );
    if !beda.is_empty() {
        return Err(format!(
            "Pagu di laporan {nama_bulan} berbeda dari {nama_dpa} di {} rekening: {}. Pilih laporan bulan lain, atau ekspor tanpa realisasi.",
            beda.len(), ringkas(&beda),
        ));
    }
    if !minus.is_empty() {
        return Err(format!(
            "Realisasi sampai {nama_bulan} minus di {} rekening: {}. Pilih laporan bulan lain, atau ekspor tanpa realisasi.",
            minus.len(), ringkas(&minus),
        ));
    }
    if !lebih.is_empty() {
        return Err(format!(
            "Realisasi sampai {nama_bulan} melebihi pagu di {} rekening: {}. Pilih laporan bulan lain, atau ekspor tanpa realisasi.",
            lebih.len(), ringkas(&lebih),
        ));
    }
    Ok(hasil)
}

/// `bulan` (1-12) memilih laporan realisasi yang ikut; None berarti hanya DPA dan anggaran kasnya.
fn susun(conn: &Connection, anggaran_id: i64, bulan: Option<usize>) -> Hasil<Value> {
    let kas = anggaran_kas::baca(conn, anggaran_id)?;
    let tahun = kas.tahun;
    let id = kas.dasar.penetapan_id.ok_or("Belum ada tag DPA yang memuat rincian sampai item. Beri tag DPA dulu di halaman Anggaran.")?;
    let dpa = get_penetapan_by_id(conn, id)?;
    let isian = |x: Option<String>| x.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let tanggal = isian(dpa.dasar.tanggal).ok_or_else(|| format!("Tanggal pengesahan {} belum diisi. Lengkapi dulu di halaman Anggaran.", dpa.nama))?;

    let sub = susun_kas(kas)?;
    let detail = bulan.map(|b| susun_detail(conn, anggaran_id, b, &dpa.nama, &sub)).transpose()?;
    let dibuat: String = conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0)).map_err(e)?;
    let judul = match bulan {
        Some(b) => format!("Ekspor Aerarium {} {tahun}", BULAN[b - 1]),
        None => format!("Ekspor Aerarium {} {tahun}", dpa.nama),
    };
    let anggaran_kas: Vec<Value> = sub
        .iter()
        .map(|s| {
            let bulan: Vec<Value> = (0..12).map(|i| angka(s.rekening.iter().map(|r| r.bulan[i]).sum())).collect();
            let rekening: Vec<Value> = s
                .rekening
                .iter()
                .map(|r| json!({ "kode": r.kode, "uraian": r.uraian, "pagu": angka(r.pagu), "bulan": r.bulan.map(angka) }))
                .collect();
            json!({ "kode": s.kode, "uraian": s.uraian, "pagu": angka(s.pagu()), "bulan": bulan, "rekening": rekening })
        })
        .collect();
    Ok(json!({
        "meta": { "format": FORMAT, "versi": VERSI, "generated_by": "Aerarium", "generated_at": dibuat, "source_file": judul },
        "dpa": {
            "tahun": tahun, "jenis": dpa.jenis, "nama": format!("{} {tahun}", dpa.nama), "pergeseran_ke": dpa.pergeseran_ke,
            "nomor": isian(dpa.dasar.nomor), "tanggal": tanggal, "total_pagu": angka(sub.iter().map(Sub::pagu).sum()),
        },
        "anggaran_kas": anggaran_kas,
        "snapshot": bulan.map(|b| json!({ "tahun": tahun, "bulan": b, "catatan": "" })),
        "detail": detail.unwrap_or_default(),
    }))
}

pub fn ekspor(conn: &Connection, anggaran_id: i64, bulan: Option<usize>, path: &str) -> Hasil<()> {
    let isi = susun(conn, anggaran_id, bulan)?;
    std::fs::write(path, serde_json::to_string_pretty(&isi).map_err(e)?).map_err(|g| format!("Berkas tidak bisa disimpan: {g}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::anggaran;
    use crate::models::anggaran::{DasarHukum, TetapkanInput};
    use std::collections::HashMap;

    const SUB: &str = "2.13.01.2.01.0006";
    const ATK: &str = "5.1.02.01.001.00024";
    const GAJI: &str = "5.1.01.01.001.00001";

    /// ATK Rp 1.200.000 dan gaji Rp 7.000.000, kode sub kegiatannya tanpa nol di depan
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!(
            "INSERT INTO tahun_anggaran (id, tahun, aktif) VALUES (1, 2027, 1);
             INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
             INSERT INTO master_program (id, kode, uraian) VALUES (901, 'P', 'P');
             INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (901, 901, 'K', 'K');
             INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (901, 901, '2.13.1.2.1.6', 'Sub karangan');
             INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '{ATK}', 'ATK', 6), (902, '{GAJI}', 'Gaji', 6);
             INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 901, 9000000);
             INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901), (2, 1, 902);
             INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) SELECT id, id, 'x' FROM rincian_rekening;
             INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) SELECT id, id, 'y' FROM rincian_rekening;
             INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, spesifikasi, satuan, volume, harga) VALUES
                (1, 1, 'ITEM-RAHASIA', 'SPEK-RAHASIA', 'bh', 12, 100000), (2, 2, 'ITEM-RAHASIA', NULL, 'Tahun', 1, 7000000);"
        ))
        .unwrap();
        conn
    }

    fn dpa(conn: &Connection) {
        let t = |x: &str| Some(x.to_string());
        let dasar = DasarHukum {
            tanggal: t("2027-01-04"), perda_nomor: t("1"), perda_tanggal: t("2026-12-30"),
            perkada_nomor: t("2"), perkada_tanggal: t("2026-12-31"), nomor: t("CONTOH/1"), ..Default::default()
        };
        anggaran::tetapkan(conn, TetapkanInput { anggaran_id: 1, jenis: "DPA".into(), rekam_id: None, dasar }).unwrap();
    }

    fn siap() -> Connection {
        let conn = db();
        dpa(&conn);
        anggaran_kas::isi_kosong(&conn, 1, &HashMap::new()).unwrap();
        conn
    }

    fn lpj(conn: &Connection, kode: &str, bulan: i64, pagu: f64, sd_lalu: f64, nominal: f64) {
        conn.execute(
            "INSERT OR REPLACE INTO realisasi_rekening (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal, sd_lalu, pagu, uraian_sub_kegiatan, uraian_rekening)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, 's', 'r')",
            params![SUB, kode, bulan, nominal, sd_lalu, pagu],
        ).unwrap();
    }

    #[test]
    fn berkas_memuat_dpa_kas_dan_realisasi_yang_saling_cocok() {
        let conn = siap();
        lpj(&conn, ATK, 3, 1_200_000.4, 200_000.25, 100_000.5);
        lpj(&conn, GAJI, 3, 7_000_000.0, 1_000_000.0, 500_000.0);
        // Laporan bulan lain tidak ikut
        lpj(&conn, ATK, 4, 1_200_000.0, 300_000.75, 900.0);
        let isi = susun(&conn, 1, Some(3)).unwrap();
        assert_eq!(isi["meta"]["format"], "aerarium-displan");
        assert_eq!(isi["dpa"], json!({
            "tahun": 2027, "jenis": "DPA", "nama": "DPA 2027", "pergeseran_ke": null, "nomor": "CONTOH/1", "tanggal": "2027-01-04", "total_pagu": 8_200_000,
        }));
        let kas = &isi["anggaran_kas"][0];
        assert_eq!((&kas["kode"], &kas["pagu"], &kas["rekening"][1]["bulan"][0]), (&json!(SUB), &json!(8_200_000), &json!(100_000)));
        assert_eq!(kas["bulan"].as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).sum::<i64>(), 8_200_000);
        assert_eq!(isi["snapshot"], json!({ "tahun": 2027, "bulan": 3, "catatan": "" }));
        let detail = isi["detail"].as_array().unwrap();
        assert_eq!(detail.iter().map(|d| d["kode"].as_str().unwrap()).collect::<Vec<_>>(), [SUB, GAJI, ATK]);
        assert_eq!(detail[0], json!({
            "kode": SUB, "uraian": "Sub karangan", "level": "sub_kegiatan", "parent_kode": null, "pagu": 8_200_000,
            "realisasi_bulan_ini": 600_000.5, "realisasi_sd_bulan_ini": 1_800_000.75, "sisa": 6_399_999.25,
        }));
        assert_eq!((&detail[2]["parent_kode"], &detail[2]["pagu"], &detail[2]["sisa"]), (&json!(SUB), &json!(1_200_000), &json!(899_999.25)));
        assert!(!isi.to_string().contains("RAHASIA"));
    }

    #[test]
    fn tanpa_realisasi_hanya_dpa_dan_kas() {
        let conn = siap();
        let path = std::env::temp_dir().join(format!("aerarium-displan-{}.json", std::process::id()));
        ekspor(&conn, 1, None, path.to_str().unwrap()).unwrap();
        let isi: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!((&isi["snapshot"], &isi["detail"]), (&Value::Null, &json!([])));
        assert_eq!(isi["anggaran_kas"][0]["pagu"], 8_200_000);
        assert!(susun(&conn, 1, Some(5)).unwrap_err().contains("Mei belum diunggah"));
        assert!(susun(&conn, 1, Some(13)).is_err());
    }

    #[test]
    fn ditolak_bila_belum_ada_dpa_atau_kas_tidak_sama_dengan_pagu() {
        let conn = db();
        assert!(susun(&conn, 1, None).unwrap_err().contains("tag DPA"));
        dpa(&conn);
        anggaran_kas::bagi_rata(&conn, 1, "2.13.1.2.1.6", Some(ATK), &[1]).unwrap();
        let galat = susun(&conn, 1, None).unwrap_err();
        assert!(galat.contains("1 rekening") && galat.contains(GAJI) && galat.contains("pagu Rp 7.000.000, 12 bulan Rp 0"), "{galat}");
    }

    #[test]
    fn ditolak_bila_laporan_tidak_cocok_dengan_dpa() {
        let conn = siap();
        lpj(&conn, ATK, 3, 1_200_000.0, 0.0, 100.0);
        // Gaji tidak ada di laporan
        assert!(susun(&conn, 1, Some(3)).unwrap_err().contains(GAJI));
        lpj(&conn, GAJI, 3, 7_000_000.0, 0.0, 0.0);
        susun(&conn, 1, Some(3)).unwrap();
        lpj(&conn, "5.1.02.01.001.00026", 3, 0.0, 0.0, 0.0);
        susun(&conn, 1, Some(3)).unwrap();
        lpj(&conn, "5.1.02.01.001.00026", 3, 500.0, 0.0, 0.0);
        assert!(susun(&conn, 1, Some(3)).unwrap_err().contains("tidak ada di DPA"));
        lpj(&conn, "5.1.02.01.001.00026", 3, 0.0, 0.0, 0.0);
        // Koreksi satu bulan boleh minus, jumlah sejak Januari tidak
        lpj(&conn, ATK, 3, 1_200_000.0, 500.0, -400.0);
        assert_eq!(susun(&conn, 1, Some(3)).unwrap()["detail"][0]["realisasi_bulan_ini"], -400);
        lpj(&conn, ATK, 3, 1_200_000.0, 300.0, -400.0);
        assert!(susun(&conn, 1, Some(3)).unwrap_err().contains("minus"));
        lpj(&conn, ATK, 3, 1_200_000.0, 1_200_000.0, 1.0);
        assert!(susun(&conn, 1, Some(3)).unwrap_err().contains("melebihi pagu"));
    }

    #[test]
    fn kode_sub_kegiatan_dibakukan() {
        assert_eq!(kode_baku("2.13.1.2.1.6").unwrap(), SUB);
        assert_eq!(kode_baku(SUB).unwrap(), SUB);
        for salah in ["X.XX.01.2.01.0001", "2.13.01.2.01", "2.13.01.2.01.12345", "2.13.01.2..0001"] {
            assert!(kode_baku(salah).is_err(), "{salah}");
        }
    }
}
