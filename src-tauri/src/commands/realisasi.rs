//! Penjagaan kredit: realisasi tiap rekening menurut LPJ Administratif (SPJ Fungsional) yang
//! diunduh dari SIPD, satu laporan per bulan, disandingkan dengan pagunya.
//!
//! Laporan hanya memuat nominal, bukan volume. Isinya terpisah dari rencana dan dari realisasi
//! per item, dan kuncinya kode, jadi tidak terpengaruh perpindahan uji coba. Perkiraan
//! kebutuhan sampai akhir tahun dihitung di `src/lib/kredit.ts`.

use std::collections::{BTreeMap, HashMap, HashSet};

use calamine::{open_workbook, Data, Range, Reader, Xlsx};
use rusqlite::{params, Connection};
use serde::Serialize;

use super::ancer_ancer::baca_nominal;
use super::nomenklatur::{kunci_kode, rapikan};
use super::ruang_kerja;

type Hasil<T> = Result<T, String>;

fn e(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) const BULAN: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November",
    "Desember",
];
const BUKAN_LPJ: &str = "Bukan LPJ Administratif (SPJ Fungsional) dari SIPD";

// ── Baca laporan ─────────────────────────────────────────────────────────────

#[derive(Debug, PartialEq)]
struct Baris {
    sub: String,
    uraian_sub: String,
    kode: String,
    uraian: String,
    pagu: f64,
    /// Jumlah semua cara bayar sampai bulan sebelumnya
    sd_lalu: f64,
    bulan_ini: f64,
}

#[derive(Debug)]
struct Laporan {
    tahun: i64,
    /// 1 sampai 12
    bulan: usize,
    baris: Vec<Baris>,
}

fn baca(path: &str) -> Hasil<Laporan> {
    let mut buku: Xlsx<_> = open_workbook(path).map_err(|g| format!("Berkas tidak bisa dibuka: {g}"))?;
    let lembar = buku.worksheets().into_iter().map(|(_, r)| r).find(|r| !r.is_empty()).ok_or("Berkas kosong")?;
    baca_lembar(&lembar)
}

fn baca_lembar(r: &Range<Data>) -> Hasil<Laporan> {
    let (akhir, lebar) = r.end().ok_or("Berkas kosong")?;
    let sel = |b: u32, k: u32| r.get_value((b, k)).map(|c| rapikan(&c.to_string())).unwrap_or_default();
    let nominal = |b: u32, k: u32| match r.get_value((b, k)) {
        Some(Data::Float(n)) => Ok(*n),
        Some(Data::Int(n)) => Ok(*n as f64),
        // Nomor baris di pesan mengikuti Excel, yang mulai dari 1
        _ => baca_nominal(&sel(b, k).replace("Rp", ""))
            .ok_or_else(|| format!("Nominal di baris {} tidak dikenali: \"{}\"", b + 1, sel(b, k))),
    };

    // ── Kepala ──
    let kepala = (0..=akhir).find(|b| sel(*b, 0) == "Kode Rekening").ok_or(BUKAN_LPJ)?;
    let isian = |label: &str| {
        (0..kepala).find_map(|b| {
            let teks = sel(b, 0);
            let (nama, isi) = teks.split_once(':')?;
            (nama.trim() == label).then(|| isi.trim().to_string())
        })
    };
    if !(0..kepala).any(|b| sel(b, 0).to_uppercase().contains("SPJ FUNGSIONAL")) {
        return Err(BUKAN_LPJ.into());
    }
    let tahun = isian("Tahun Anggaran").and_then(|t| t.parse().ok()).ok_or("Tahun anggaran tidak ditemukan di kepala berkas")?;
    let bulan = isian("Bulan")
        .and_then(|b| BULAN.iter().position(|n| n.eq_ignore_ascii_case(&b)))
        .ok_or("Bulan laporan tidak ditemukan di kepala berkas")? + 1;
    let kolom = |judul: &str| (0..=lebar).find(|k| sel(kepala, *k).starts_with(judul));
    let cara_bayar: Vec<u32> = ["SPJ - LS Gaji", "SPJ - LS Barang", "SPJ - UP/GU/TU"].iter().filter_map(|j| kolom(j)).collect();
    // Tiap cara bayar punya tiga kolom. SIPD mengosongkan judul ketiganya di UP/GU/TU
    let judul_cocok = cara_bayar.iter().all(|k| {
        ["s.d. Bulan Lalu", "Bulan Ini", "s.d. Bulan Ini"].iter().zip(*k..).all(|(judul, k)| {
            let tertulis = sel(kepala + 1, k);
            tertulis.is_empty() || tertulis.eq_ignore_ascii_case(judul)
        })
    });
    let (Some(pagu), Some(jumlah), 3, true) = (kolom("Jumlah Anggaran"), kolom("Jumlah SPJ"), cara_bayar.len(), judul_cocok) else {
        return Err("Susunan kolomnya berbeda dari LPJ Administratif SIPD yang dikenali".into());
    };

    // ── Isi ──
    let baca_baris = |b: u32| -> Hasil<(f64, f64, f64)> {
        let (mut sd_lalu, mut bulan_ini) = (0.0, 0.0);
        let salah = || format!("Jumlah SPJ di baris {} tidak sama dengan rinciannya", b + 1);
        for k in &cara_bayar {
            let (lalu, ini) = (nominal(b, *k)?, nominal(b, k + 1)?);
            if (lalu + ini - nominal(b, k + 2)?).abs() >= 0.5 {
                return Err(salah());
            }
            sd_lalu += lalu;
            bulan_ini += ini;
        }
        if (sd_lalu + bulan_ini - nominal(b, jumlah)?).abs() >= 0.5 {
            return Err(salah());
        }
        Ok((nominal(b, pagu)?, sd_lalu, bulan_ini))
    };
    let mut total = None;
    let mut sub: Option<(String, String)> = None;
    let mut baris = Vec::<Baris>::new();
    let mut pernah = HashSet::new();
    for b in kepala + 2..=akhir {
        let kode = sel(b, 0);
        // Di bawahnya penerimaan, potongan, dan pajak
        if kode == "JUMLAH" {
            break;
        }
        // Baris nomor kolom juga bisa berisi angka 5, tetapi tidak di kolom kode
        if kode == "5" && total.is_none() {
            total = Some(baca_baris(b)?);
            continue;
        }
        let ruas: Vec<&str> = kode.split('.').collect();
        if ruas.len() != 6 {
            continue;
        }
        // Urusan 5 juga ada, jadi yang membedakan adalah panjang ruas terakhirnya:
        // sub kegiatan 2.13.01.2.01.0001, rekening 5.1.02.01.001.00026
        if ruas[5].len() == 4 {
            sub = Some((kode, sel(b, 1)));
            continue;
        }
        let (kode_sub, uraian_sub) = sub.clone().ok_or_else(|| format!("Baris {} tidak berada di bawah sub kegiatan", b + 1))?;
        if !pernah.insert((kode_sub.clone(), kode.clone())) {
            return Err(format!("Rekening {kode} muncul lebih dari sekali di sub kegiatan {kode_sub}"));
        }
        let (pagu, sd_lalu, bulan_ini) = baca_baris(b)?;
        baris.push(Baris { sub: kode_sub, uraian_sub, kode, uraian: sel(b, 1), pagu, sd_lalu, bulan_ini });
    }
    let total = total.ok_or("Baris BELANJA DAERAH tidak ditemukan")?;
    let hitung = baris.iter().fold((0.0, 0.0, 0.0), |t, b| (t.0 + b.pagu, t.1 + b.sd_lalu, t.2 + b.bulan_ini));
    if [(total.0, hitung.0), (total.1, hitung.1), (total.2, hitung.2)].iter().any(|(a, b)| (a - b).abs() >= 0.5) {
        return Err("Jumlah rekening yang terbaca tidak sama dengan BELANJA DAERAH di laporan".into());
    }
    Ok(Laporan { tahun, bulan, baris })
}

// ── Simpan ───────────────────────────────────────────────────────────────────

/// Simpan semua laporan, atau tidak satu pun bila ada yang tidak bisa dibaca. Laporan bulan yang
/// sama diganti. Mengembalikan bulan yang tersimpan.
pub fn unggah(conn: &Connection, anggaran_id: i64, paths: &[String]) -> Hasil<Vec<usize>> {
    let tahun: i64 = conn
        .query_row(
            "SELECT t.tahun FROM anggaran a JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE a.id = ?1",
            [anggaran_id], |r| r.get(0),
        )
        .map_err(e)?;
    let tx = conn.unchecked_transaction().map_err(e)?;
    let mut tersimpan = Vec::new();
    for path in paths {
        let nama = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let l = baca(path).map_err(|g| format!("{nama}: {g}"))?;
        if l.tahun != tahun {
            return Err(format!("{nama}: laporan ini untuk tahun {}, sedangkan tahun yang aktif {tahun}", l.tahun));
        }
        if tersimpan.contains(&l.bulan) {
            return Err(format!("{nama}: ada dua laporan bulan {} yang dipilih", BULAN[l.bulan - 1]));
        }
        hapus(&tx, anggaran_id, l.bulan)?;
        for b in &l.baris {
            tx.execute(
                "INSERT INTO realisasi_rekening
                    (anggaran_id, kode_sub_kegiatan, kode_rekening, bulan, nominal, sd_lalu, pagu, uraian_sub_kegiatan, uraian_rekening)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![anggaran_id, b.sub, b.kode, l.bulan as i64, b.bulan_ini, b.sd_lalu, b.pagu, b.uraian_sub, b.uraian],
            ).map_err(e)?;
        }
        tersimpan.push(l.bulan);
    }
    tx.commit().map_err(e)?;
    tersimpan.sort();
    Ok(tersimpan)
}

pub fn hapus(conn: &Connection, anggaran_id: i64, bulan: usize) -> Hasil<()> {
    conn.execute("DELETE FROM realisasi_rekening WHERE anggaran_id = ?1 AND bulan = ?2", params![anggaran_id, bulan as i64])
        .map(|_| ()).map_err(e)
}

/// `setahun` None mengembalikan ke perkiraan otomatis.
pub fn simpan_kebutuhan(conn: &Connection, anggaran_id: i64, sub: &str, rekening: &str, setahun: Option<f64>) -> Hasil<()> {
    match setahun {
        Some(n) if !n.is_finite() || n < 0.0 => return Err("Kebutuhan setahun tidak bisa dipakai".into()),
        Some(n) => conn.execute(
            "INSERT INTO kebutuhan_rekening (anggaran_id, kode_sub_kegiatan, kode_rekening, setahun) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (anggaran_id, kode_sub_kegiatan, kode_rekening) DO UPDATE SET setahun = excluded.setahun",
            params![anggaran_id, sub, rekening, n],
        ),
        None => conn.execute(
            "DELETE FROM kebutuhan_rekening WHERE anggaran_id = ?1 AND kode_sub_kegiatan = ?2 AND kode_rekening = ?3",
            params![anggaran_id, sub, rekening],
        ),
    }
    .map(|_| ()).map_err(e)
}

// ── Tampilkan ────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct InfoLaporan {
    pub bulan: usize,
    pub diunggah: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Kredit {
    pub kode_sub: String,
    pub uraian_sub: String,
    pub kode: String,
    pub uraian: String,
    /// Menurut laporan terakhir; None bila rekeningnya tidak ada di laporan itu
    pub pagu_sipd: Option<f64>,
    /// Menurut rincian yang sedang dibuka; None bila rekeningnya tidak ada di sana
    pub pagu_rincian: Option<f64>,
    /// Sampai bulan laporan terakhir
    pub realisasi: f64,
    /// Realisasi tiap bulan; None bila laporan bulan itu belum diunggah
    pub bulan: [Option<f64>; 12],
    pub kebutuhan: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct DaftarKredit {
    pub uji_coba: Option<String>,
    pub laporan: Vec<InfoLaporan>,
    pub baris: Vec<Kredit>,
}

pub fn daftar(conn: &Connection, anggaran_id: i64) -> Hasil<DaftarKredit> {
    let laporan: Vec<InfoLaporan> = conn
        .prepare("SELECT bulan, MAX(created_at) FROM realisasi_rekening WHERE anggaran_id = ?1 GROUP BY bulan ORDER BY bulan")
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| Ok(InfoLaporan { bulan: r.get::<_, i64>(0)? as usize, diunggah: r.get(1)? }))?.collect()
        })
        .map_err(e)?;
    let mut semua = BTreeMap::<(String, String), Kredit>::new();

    for sub in ruang_kerja::baca_isi(conn, anggaran_id)?.sub_kegiatan {
        for rek in &sub.rekening {
            let total: f64 = rek.pengelompokan.iter().flat_map(|p| &p.keterangan).flat_map(|k| &k.item).map(|i| i.total()).sum();
            let k = semua.entry((kunci_kode(&sub.kode), kunci_kode(&rek.kode))).or_insert_with(|| Kredit {
                kode_sub: sub.kode.clone(), uraian_sub: sub.uraian.clone(), kode: rek.kode.clone(), uraian: rek.uraian.clone(),
                ..Default::default()
            });
            *k.pagu_rincian.get_or_insert(0.0) += total;
        }
    }

    // Bulan terakhir dibaca paling akhir, jadi pagu dan realisasinya yang berlaku
    let mut stmt = conn
        .prepare(
            "SELECT kode_sub_kegiatan, uraian_sub_kegiatan, kode_rekening, uraian_rekening, bulan, nominal, sd_lalu, pagu
             FROM realisasi_rekening WHERE anggaran_id = ?1 ORDER BY bulan",
        )
        .map_err(e)?;
    let terakhir = laporan.last().map_or(0, |l| l.bulan);
    let mut rows = stmt.query([anggaran_id]).map_err(e)?;
    while let Some(r) = rows.next().map_err(e)? {
        let (sub, kode): (String, String) = (r.get(0).map_err(e)?, r.get(2).map_err(e)?);
        let (bulan, nominal, sd_lalu): (i64, f64, f64) = (r.get(4).map_err(e)?, r.get(5).map_err(e)?, r.get(6).map_err(e)?);
        let k = semua.entry((kunci_kode(&sub), kunci_kode(&kode))).or_default();
        (k.kode_sub, k.kode) = (sub, kode);
        (k.uraian_sub, k.uraian) = (r.get(1).map_err(e)?, r.get(3).map_err(e)?);
        k.bulan[bulan as usize - 1] = Some(nominal);
        k.realisasi = sd_lalu + nominal;
        if bulan as usize == terakhir {
            k.pagu_sipd = Some(r.get(7).map_err(e)?);
        }
    }

    let kebutuhan: HashMap<(String, String), f64> = conn
        .prepare("SELECT kode_sub_kegiatan, kode_rekening, setahun FROM kebutuhan_rekening WHERE anggaran_id = ?1")
        .and_then(|mut s| s.query_map([anggaran_id], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.collect())
        .map_err(e)?;
    let mut baris: Vec<Kredit> = semua.into_values().collect();
    for k in &mut baris {
        k.kebutuhan = kebutuhan.get(&(k.kode_sub.clone(), k.kode.clone())).copied();
        // Laporan bulan itu ada tetapi rekeningnya belum: belum ada realisasinya
        for l in &laporan {
            k.bulan[l.bulan - 1].get_or_insert(0.0);
        }
    }
    baris.sort_by(|a, b| (&a.kode_sub, &a.kode).cmp(&(&b.kode_sub, &b.kode)));
    Ok(DaftarKredit { uji_coba: ruang_kerja::get_uji_coba_aktif(conn, anggaran_id)?.map(|u| u.nama), laporan, baris })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_xlsxwriter::Workbook;

    const SUB: &str = "2.13.01.2.01.0001";
    const SUB5: &str = "5.01.01.2.01.0002";
    const ATK: &str = "5.1.02.01.001.00024";
    const LISTRIK: &str = "5.1.02.02.001.00061";

    /// Kode, pagu, lalu "s.d. bulan lalu" dan "bulan ini" untuk LS gaji, LS barang, dan UP/GU/TU
    type Isi = (&'static str, f64, [f64; 6]);

    fn rp(n: f64) -> String {
        let bulat = format!("{:.2}", n.abs());
        let (utuh, desimal) = bulat.split_once('.').unwrap();
        let ribuan: Vec<&str> = utuh.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap()).collect();
        format!("{}Rp{},{desimal}", if n < 0.0 { "-" } else { "" }, ribuan.join("."))
    }

    fn tulis(nama: &str, tahun: i64, bulan: &str, isi: &[Isi], total: Isi) -> String {
        let mut buku = Workbook::new();
        let ws = buku.add_worksheet();
        let mut teks = |b: u32, k: u16, t: &str| { ws.write_string(b, k, t).unwrap(); };
        for (b, t) in [format!("Tahun Anggaran : {tahun}"), "(SPJ FUNGSIONAL)".into(), format!("Bulan : {bulan}")].iter().enumerate() {
            teks(b as u32, 0, t);
        }
        for (k, t) in [(0, "Kode Rekening"), (1, "Uraian"), (2, "Jumlah Anggaran"), (3, "SPJ - LS Gaji"),
            (6, "SPJ - LS Barang & Jasa"), (9, "SPJ - UP/GU/TU"),
            (12, "Jumlah SPJ (LS + UP/GU/TU) s.d Bulan ini"), (13, "Sisa Pagu Anggaran")] {
            teks(4, k, t);
        }
        // Kolom UP/GU/TU tanpa judul, seperti berkas aslinya
        for k in [3, 6] {
            for (i, t) in ["s.d. Bulan Lalu", "Bulan Ini", "s.d. Bulan Ini"].iter().enumerate() {
                teks(5, k + i as u16, t);
            }
        }
        teks(6, 0, "1");
        for (i, (kode, pagu, n)) in std::iter::once(&total).chain(isi).enumerate() {
            let b = 7 + i as u32;
            teks(b, 0, kode);
            teks(b, 1, &format!("Nama {kode}"));
            teks(b, 2, &rp(*pagu));
            for c in 0..3 {
                teks(b, 3 + 3 * c as u16, &rp(n[2 * c]));
                teks(b, 4 + 3 * c as u16, &rp(n[2 * c + 1]));
                teks(b, 5 + 3 * c as u16, &rp(n[2 * c] + n[2 * c + 1]));
            }
            teks(b, 12, &rp(n.iter().sum()));
        }
        let b = 8 + isi.len() as u32;
        teks(b, 0, "JUMLAH");
        teks(b + 1, 0, "- Potongan:");
        let path = std::env::temp_dir().join(format!("aerarium-lpj-{}-{nama}.xlsx", std::process::id()));
        buku.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn november(nama: &str) -> String {
        tulis(nama, 2030, "November", &[
            (SUB, 3000.0, [0.0, 0.0, 100.5, 0.0, 200.0, 50.0]),
            ("5.1", 3000.0, [0.0, 0.0, 100.5, 0.0, 200.0, 50.0]),
            (ATK, 1000.0, [0.0, 0.0, 100.5, 0.0, 200.0, 50.0]),
            (LISTRIK, 2000.0, [0.0; 6]),
            (SUB5, 1_500_000.0, [0.0; 6]),
            (ATK, 1_500_000.0, [0.0, 0.0, 0.0, 0.0, 1000.0, -400.0]),
        ], ("5", 1_503_000.0, [0.0, 0.0, 100.5, 0.0, 1200.0, -350.0]))
    }

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, 'P', 'P');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, '2.13.01.2.01.01', 'S');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '{ATK}', 'ATK', 6);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 0);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x');
            INSERT INTO rincian_item (rincian_keterangan_id, uraian, satuan, volume, harga) VALUES (1, 'a', 'Rim', 2, 400), (1, 'b', 'Rim', 1, 100);
        ")).unwrap();
        conn
    }

    #[test]
    fn laporan_dibaca_per_sub_kegiatan_dan_semua_cara_bayar_dijumlah() {
        let l = baca(&november("baca")).unwrap();
        assert_eq!((l.tahun, l.bulan, l.baris.len()), (2030, 11, 3));
        let ringkas: Vec<_> = l.baris.iter().map(|b| (b.sub.as_str(), b.kode.as_str(), b.pagu, b.sd_lalu, b.bulan_ini)).collect();
        assert_eq!(ringkas, [
            (SUB, ATK, 1000.0, 300.5, 50.0),
            (SUB, LISTRIK, 2000.0, 0.0, 0.0),
            // Urusan 5 tidak tertukar dengan rekening, dan koreksi bisa minus
            (SUB5, ATK, 1_500_000.0, 1000.0, -400.0),
        ]);
    }

    #[test]
    fn laporan_yang_tidak_utuh_ditolak() {
        let baris = (ATK, 1000.0, [0.0; 6]);
        let kurang = tulis("kurang", 2030, "Mei", &[(SUB, 0.0, [0.0; 6]), baris], ("5", 1500.0, [0.0; 6]));
        assert!(baca(&kurang).unwrap_err().contains("BELANJA DAERAH"));
        let ganda = tulis("ganda", 2030, "Mei", &[(SUB, 0.0, [0.0; 6]), baris, baris], ("5", 2000.0, [0.0; 6]));
        assert!(baca(&ganda).unwrap_err().contains("lebih dari sekali"));
        let conn = db();
        let lain = tulis("tahun", 2029, "Mei", &[(SUB, 0.0, [0.0; 6]), baris], ("5", 1000.0, [0.0; 6]));
        assert!(unggah(&conn, 1, &[november("utuh"), lain]).unwrap_err().contains("2029"));
        // Satu berkas gagal, tidak satu pun tersimpan
        assert!(daftar(&conn, 1).unwrap().laporan.is_empty());
    }

    #[test]
    fn realisasi_mengikuti_laporan_terakhir_dan_disandingkan_dengan_rincian() {
        let conn = db();
        let maret = tulis("maret", 2030, "Maret", &[(SUB, 900.0, [0.0; 6]), (ATK, 900.0, [0.0, 0.0, 0.0, 0.0, 20.0, 30.0])],
            ("5", 900.0, [0.0, 0.0, 0.0, 0.0, 20.0, 30.0]));
        assert_eq!(unggah(&conn, 1, &[november("dua"), maret.clone()]).unwrap(), [3, 11]);
        // Mengunggah ulang mengganti, bukan menambah
        unggah(&conn, 1, &[maret]).unwrap();
        simpan_kebutuhan(&conn, 1, SUB, ATK, Some(950.0)).unwrap();
        let d = daftar(&conn, 1).unwrap();
        assert_eq!(d.laporan.iter().map(|l| l.bulan).collect::<Vec<_>>(), [3, 11]);
        assert_eq!(d.baris.len(), 3);
        // Kode sub kegiatan di rincian tanpa nol di depan tetap dikenali sebagai yang sama
        let atk = &d.baris[0];
        assert_eq!((atk.kode_sub.as_str(), atk.pagu_sipd, atk.pagu_rincian, atk.kebutuhan), (SUB, Some(1000.0), Some(900.0), Some(950.0)));
        // Bulan April sampai Oktober belum diunggah, tetapi jumlahnya sudah ada di laporan November
        assert_eq!((atk.realisasi, atk.bulan[2], atk.bulan[3], atk.bulan[10]), (350.5, Some(30.0), None, Some(50.0)));
        assert_eq!((d.baris[1].pagu_rincian, d.baris[1].bulan[2]), (None, Some(0.0)));

        hapus(&conn, 1, 11).unwrap();
        simpan_kebutuhan(&conn, 1, SUB, ATK, None).unwrap();
        let d = daftar(&conn, 1).unwrap();
        assert_eq!(d.baris.iter().map(|b| (b.realisasi, b.pagu_sipd, b.kebutuhan)).collect::<Vec<_>>(), [(50.0, Some(900.0), None)]);
    }
}
