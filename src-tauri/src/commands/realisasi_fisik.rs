//! Realisasi fisik per item: barang dan jasa yang benar-benar diterima, bukan yang dibayar.
//! LPJ SIPD hanya memuat nominal, jadi fisiknya dikumpulkan lewat lembar Excel: Aerarium membuat
//! satu lembar per bidang per bulan, bidang mengisi yang diterima, lalu lembarnya dimasukkan
//! kembali. Persentasenya ditampilkan per item apa adanya. Laporan daerah meminta satu angka
//! per sub kegiatan, dan cara menggabungkannya bisa diganti (lihat `GABUNGAN` dan fisik.ts).
//!
//! Metodenya mengikuti pedoman realisasi fisik OPD: A (volume), B (layanan per bulan), C (persen
//! selesai), dan E (nilai yang diterima), ditebak dari satuan dan bisa diganti. Item dikenali dari id-nya, yang tetap walaupun rinciannya digeser. Daftar itemnya
//! menurut DPA atau pergeseran terakhir, atau anggaran utama sebelum ada DPA, bukan uji coba.
//! Rekening gaji tidak ikut, karena dihitung dari kali pembayarannya di LPJ (metode D).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use calamine::{open_workbook, Data, Range, Reader, Xlsx};
use rusqlite::{params, Connection, OptionalExtension};
use rust_xlsxwriter::*;
use serde::{Deserialize, Serialize};

use super::ancer_ancer::baca_nominal;
use super::bandingkan::angka;
use super::nomenklatur::{kunci_kode, rapikan};
use super::realisasi::BULAN;
use super::rekening::uraian_tampil;
use super::tautan_shs::rekening_gaji;
use super::{anggaran_kas, bidang, nama_tahun};
use crate::models::ruang_kerja::IsiItem;

type Hasil<T> = Result<T, String>;

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

// ── Baca ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Cara {
    pub metode: String,
    /// Jumlah penuhnya bila bukan menurut volume anggaran: bulan layanan untuk B, volume yang
    /// dirinci sendiri untuk A
    pub target: Option<f64>,
    /// Satuan volume yang dirinci sendiri
    #[serde(default)]
    pub satuan: Option<String>,
    /// Bulan sejak kebutuhannya terpenuhi di bawah pagu, jadi dihitung 100%
    #[serde(default)]
    pub selesai: Option<usize>,
    #[serde(default)]
    pub alasan: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct Item {
    pub id: i64,
    pub uraian: String,
    pub spesifikasi: String,
    pub kelompok: String,
    pub satuan: String,
    /// Semua koefisien sudah dikalikan; 0 bila itemnya sudah tidak ada di anggaran
    pub volume: f64,
    /// Sudah termasuk PPN
    pub harga: f64,
    pub cara: Cara,
    /// Metode menurut satuannya, sebelum diganti
    pub bawaan: &'static str,
    /// Satuan dan jumlah penuhnya menurut metode; realisasi di bawah ini memakai satuan yang sama
    pub ukuran: String,
    pub target: f64,
    pub sd_lalu: f64,
    /// None bila belum diisi bulan ini
    pub bulan_ini: Option<f64>,
    /// Bukti tiap bulan, misalnya nomor BAST
    pub bukti: Vec<(usize, String)>,
    /// Nilai dibayar bulan ini kalau ditulis sendiri
    pub nilai_ditulis: Option<f64>,
    /// Sampai bulan ini
    pub nilai: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct RekeningFisik {
    pub kode: String,
    pub uraian: String,
    pub nilai: f64,
    /// Realisasi sampai bulan ini menurut LPJ; None bila LPJ bulan ini belum diunggah
    pub lpj: Option<f64>,
    pub item: Vec<Item>,
}

#[derive(Debug, Serialize, Clone)]
pub struct SubFisik {
    pub kode: String,
    pub uraian: String,
    pub program: String,
    pub bidang: Option<String>,
    pub rekening: Vec<RekeningFisik>,
}

#[derive(Debug, Serialize)]
pub struct Bidang {
    pub nama: String,
    pub sub: usize,
    pub item: usize,
    /// Kapan lembar tiap bulan dimasukkan
    pub masuk: [Option<String>; 12],
}

#[derive(Debug, Serialize)]
pub struct DaftarFisik {
    pub tahun: i64,
    pub dasar: String,
    pub bidang: Vec<Bidang>,
    pub sub: Vec<SubFisik>,
    /// Cara menggabungkan item menjadi satu angka per sub kegiatan, salah satu dari `GABUNGAN`
    pub gabungan: String,
    /// Menurut LPJ bulan ini; kosong bila belum diunggah
    pub keuangan: Vec<KeuanganSub>,
    /// Program, kegiatan, dan bidang tiap sub kegiatan di anggaran maupun LPJ
    pub letak: Vec<Letak>,
    pub penanda: Penanda,
}

/// Kepala dan tanda tangan laporan, dipakai lagi di laporan berikutnya
#[derive(Debug, Serialize, Deserialize)]
pub struct Penanda {
    pub jabatan: String,
    pub nama: String,
}

#[derive(Debug, Serialize)]
pub struct KeuanganSub {
    pub kode: String,
    pub uraian: String,
    pub pagu: f64,
    /// Sampai bulan ini
    pub realisasi: f64,
    /// Bagian gaji dan TPP dari dua angka di atas
    pub pagu_gaji: f64,
    pub realisasi_gaji: f64,
}

#[derive(Debug, Serialize)]
pub struct Letak {
    pub kode: String,
    pub kode_program: String,
    pub program: String,
    pub kode_kegiatan: String,
    pub kegiatan: String,
    pub bidang: Option<String>,
}

/// Bobot pagu, rata-rata biasa, atau tidak digabung. Yang pertama bawaannya.
const GABUNGAN: [&str; 3] = ["pagu", "rata", "tidak"];

/// Volume seluruhnya dan satuannya, misalnya 3 Orang / Hari x 10 Kali menjadi 30.
fn volume_dan_satuan(i: &IsiItem) -> (f64, String) {
    let lain = [(i.koef2, &i.satuan2), (i.koef3, &i.satuan3), (i.koef4, &i.satuan4)];
    let mut volume = i.volume;
    let mut satuan = i.satuan.clone();
    for (koef, nama) in lain {
        volume *= koef.unwrap_or(1.0);
        if let (Some(_), Some(nama)) = (koef, nama) {
            satuan = format!("{satuan} x {nama}");
        }
    }
    (volume, satuan)
}

fn ada_kata(teks: &str, daftar: &[&str]) -> bool {
    teks.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|k| daftar.contains(&k))
}

/// Metode menurut satuan. Satuan Tahun baru berarti layanan bulanan kalau namanya tagihan atau
/// iuran; BBM, pemeliharaan, dan perjalanan dinas setahun tidak punya volume, jadi dihitung dari
/// nilai yang diterima. Paket dihitung per paket, karena umumnya tinggal diterima.
fn metode_bawaan(satuan: &str, nama: &str) -> &'static str {
    if ada_kata(satuan, &["bulan", "ob", "layanan"]) {
        "B"
    } else if ada_kata(satuan, &["tahun"]) {
        if ada_kata(nama, &["tagihan", "langganan", "iuran", "internet"]) { "B" } else { "E" }
    } else if ada_kata(satuan, &["ls", "dokumen", "laporan", "kajian"]) {
        "C"
    } else {
        "A"
    }
}

/// Satuan dan jumlah penuh menurut caranya. Satuan yang sudah memuat bulan, misalnya 24 Orang /
/// Bulan, memakai volume anggarannya.
fn ukuran(cara: &Cara, volume: f64, satuan: &str, harga: f64) -> (String, f64) {
    match (cara.metode.as_str(), cara.target) {
        ("B", Some(bulan)) => ("Bulan".into(), bulan),
        ("B", None) if !ada_kata(satuan, &["bulan", "ob"]) => ("Bulan".into(), 12.0),
        ("C", _) => ("%".into(), 100.0),
        ("E", _) => ("Rp".into(), volume * harga),
        ("A", Some(target)) => (cara.satuan.clone().unwrap_or_default(), target),
        _ => (satuan.to_string(), volume),
    }
}

struct Catatan {
    item_id: i64,
    sub: String,
    rekening: String,
    uraian: String,
    satuan: String,
    bulan: usize,
    volume: f64,
    nilai: Option<f64>,
    harga: f64,
    waktu: String,
    target: Option<f64>,
    bukti: String,
}

impl Catatan {
    fn nilai(&self) -> f64 {
        self.nilai.unwrap_or(self.volume * self.harga)
    }

    /// Realisasi menurut satuan yang berlaku sekarang. Yang dicatat dengan satuan lain
    /// dipindahkan menurut persentasenya, supaya mengganti cara tidak mengubah kemajuannya.
    fn terukur(&self, i: &Item) -> f64 {
        let asal = self.target.unwrap_or(i.volume);
        if self.satuan == i.ukuran || asal <= 0.0 { self.volume } else { self.volume / asal * i.target }
    }
}

fn baca_catatan(conn: &Connection, anggaran_id: i64) -> Hasil<Vec<Catatan>> {
    conn.prepare(
        "SELECT item_id, kode_sub_kegiatan, kode_rekening, uraian, satuan, bulan, volume, nilai, harga, created_at, target, bukti
         FROM realisasi_volume WHERE anggaran_id = ?1 ORDER BY bulan, item_id",
    )
    .and_then(|mut s| {
        s.query_map([anggaran_id], |r| {
            Ok(Catatan {
                item_id: r.get(0)?, sub: r.get(1)?, rekening: r.get(2)?, uraian: r.get(3)?, satuan: r.get(4)?,
                bulan: r.get(5)?, volume: r.get(6)?, nilai: r.get(7)?, harga: r.get(8)?, waktu: r.get(9)?,
                target: r.get(10)?, bukti: r.get(11)?,
            })
        })?
        .collect()
    })
    .map_err(e)
}

fn periksa_bulan(bulan: usize) -> Hasil<()> {
    if (1..=12).contains(&bulan) { Ok(()) } else { Err("Bulan tidak dikenal".into()) }
}

pub fn daftar(conn: &Connection, anggaran_id: i64, bulan: usize) -> Hasil<DaftarFisik> {
    periksa_bulan(bulan)?;
    let tahun: i64 = conn
        .query_row(
            "SELECT t.tahun FROM anggaran a JOIN tahun_anggaran t ON t.id = a.tahun_anggaran_id WHERE a.id = ?1",
            [anggaran_id], |r| r.get(0),
        )
        .map_err(e)?;
    let peta = |tabel: &str| -> Hasil<HashMap<String, String>> {
        conn.prepare(&format!("SELECT m.kode, {} FROM {tabel} m ORDER BY m.aktif", nama_tahun::uraian(tabel, "m", "?1")))
            .and_then(|mut s| s.query_map([tahun], |r| Ok((kunci_kode(&r.get::<_, String>(0)?), r.get(1)?)))?.collect())
            .map_err(e)
    };
    let program = peta("master_program")?;
    let nama_sub = peta("master_sub_kegiatan")?;
    let bidang = bidang::peta(conn)?;
    let cara: HashMap<i64, Cara> = conn
        .prepare("SELECT item_id, metode, target, alasan, satuan, selesai FROM cara_fisik WHERE anggaran_id = ?1")
        .and_then(|mut s| {
            s.query_map([anggaran_id], |r| {
                Ok((r.get(0)?, Cara {
                    metode: r.get(1)?, target: r.get(2)?, alasan: r.get(3)?, satuan: r.get(4)?, selesai: r.get(5)?,
                }))
            })?.collect()
        })
        .map_err(e)?;
    let sub_baru = |kode: &str, uraian: String| {
        let kode_program = kode.split('.').take(3).collect::<Vec<_>>().join(".");
        SubFisik {
            program: program.get(&kunci_kode(&kode_program)).cloned().unwrap_or(kode_program),
            bidang: bidang.cari(kode).map(|b| b.nama.clone()),
            kode: kode.to_string(), uraian, rekening: Vec::new(),
        }
    };

    let (dasar, isi) = anggaran_kas::isi_dasar(conn, anggaran_id)?;
    let mut sub: Vec<SubFisik> = Vec::new();
    for s in &isi.sub_kegiatan {
        let mut baru = sub_baru(&s.kode, s.uraian.clone());
        for r in s.rekening.iter().filter(|r| !rekening_gaji(&r.kode)) {
            let rek = cari_rekening(&mut baru, &r.kode, &r.uraian);
            for p in &r.pengelompokan {
                for k in &p.keterangan {
                    let kelompok = if p.label == k.label { p.label.clone() } else { format!("{} / {}", p.label, k.label) };
                    rek.item.extend(k.item.iter().map(|i| {
                        let (volume, satuan) = volume_dan_satuan(i);
                        let bawaan = metode_bawaan(&satuan, &format!("{} {}", r.uraian, i.uraian));
                        let cara = cara.get(&i.id).cloned().unwrap_or_else(|| Cara {
                            metode: bawaan.to_string(), target: None, satuan: None, selesai: None, alasan: String::new(),
                        });
                        let harga = i.harga * (1.0 + i.ppn / 100.0);
                        let (ukuran, target) = ukuran(&cara, volume, &satuan, harga);
                        Item {
                            id: i.id, uraian: i.uraian.clone(), spesifikasi: i.spesifikasi.clone().unwrap_or_default(),
                            kelompok: kelompok.clone(), satuan, volume, harga,
                            cara, bawaan, ukuran, target,
                            sd_lalu: 0.0, bulan_ini: None, bukti: Vec::new(), nilai_ditulis: None, nilai: 0.0,
                        }
                    }));
                }
            }
        }
        sub.push(baru);
    }

    let mut masuk = HashMap::<String, [Option<String>; 12]>::new();
    for c in baca_catatan(conn, anggaran_id)? {
        let i = sub.iter().position(|s| s.kode == c.sub).unwrap_or_else(|| {
            sub.push(sub_baru(&c.sub, nama_sub.get(&kunci_kode(&c.sub)).cloned().unwrap_or_default()));
            sub.len() - 1
        });
        if let Some(b) = &sub[i].bidang {
            let waktu = &mut masuk.entry(b.clone()).or_default()[c.bulan - 1];
            *waktu = waktu.take().max(Some(c.waktu.clone()));
        }
        // Yang sudah dihapus dari anggaran tetap terlihat selama ada realisasinya
        let ada = sub[i].rekening.iter().position(|r| r.item.iter().any(|x| x.id == c.item_id));
        if c.bulan > bulan || (ada.is_none() && c.volume == 0.0) {
            continue;
        }
        let rek = match ada {
            Some(j) => &mut sub[i].rekening[j],
            None => cari_rekening(&mut sub[i], &c.rekening, ""),
        };
        if ada.is_none() {
            rek.item.push(Item {
                id: c.item_id, uraian: c.uraian.clone(), spesifikasi: String::new(), kelompok: String::new(),
                satuan: c.satuan.clone(), volume: 0.0, harga: c.harga,
                cara: Cara { metode: "A".into(), target: None, satuan: None, selesai: None, alasan: String::new() }, bawaan: "A",
                ukuran: c.satuan.clone(), target: 0.0,
                sd_lalu: 0.0, bulan_ini: None, bukti: Vec::new(), nilai_ditulis: None, nilai: 0.0,
            });
        }
        let item = rek.item.iter_mut().find(|x| x.id == c.item_id).ok_or("Item tidak ditemukan")?;
        item.nilai += c.nilai();
        rek.nilai += c.nilai();
        if !c.bukti.is_empty() {
            item.bukti.push((c.bulan, c.bukti.clone()));
        }
        let terukur = c.terukur(item);
        if c.bulan == bulan {
            (item.bulan_ini, item.nilai_ditulis) = (Some(terukur), c.nilai);
        } else {
            item.sd_lalu += terukur;
        }
    }

    let lpj: HashMap<(String, String), f64> = conn
        .prepare("SELECT kode_sub_kegiatan, kode_rekening, sd_lalu + nominal FROM realisasi_rekening WHERE anggaran_id = ?1 AND bulan = ?2")
        .and_then(|mut s| {
            s.query_map(params![anggaran_id, bulan], |r| {
                Ok(((kunci_kode(&r.get::<_, String>(0)?), kunci_kode(&r.get::<_, String>(1)?)), r.get(2)?))
            })?.collect()
        })
        .map_err(e)?;
    let mut ringkas = BTreeMap::<String, (usize, usize)>::new();
    for s in &mut sub {
        s.rekening.retain(|r| !r.item.is_empty());
        s.rekening.sort_by(|a, b| a.kode.cmp(&b.kode));
        for r in s.rekening.iter_mut().filter(|_| !lpj.is_empty()) {
            r.lpj = Some(lpj.get(&(kunci_kode(&s.kode), kunci_kode(&r.kode))).copied().unwrap_or(0.0));
        }
    }
    // Sebelum yang isinya hanya gaji disisihkan
    let mut kode: Vec<String> = conn
        .prepare("SELECT DISTINCT kode_sub_kegiatan FROM realisasi_rekening WHERE anggaran_id = ?1")
        .and_then(|mut s| s.query_map([anggaran_id], |r| r.get(0))?.collect())
        .map_err(e)?;
    kode.extend(sub.iter().map(|s| s.kode.clone()));
    let nama_kegiatan = peta("master_kegiatan")?;
    let kode_master: HashMap<String, String> = conn
        .prepare("SELECT kode FROM master_sub_kegiatan ORDER BY aktif")
        .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0).map(|k| (kunci_kode(&k), k)))?.collect())
        .map_err(e)?;
    let letak = kode
        .into_iter()
        .map(|kode| {
            // LPJ bisa menulis nol di depan kode dengan cara berbeda, sedangkan tag bidang memakai kode Master Data
            let baku = kode_master.get(&kunci_kode(&kode)).cloned().unwrap_or_else(|| kode.clone());
            let kode_program = baku.split('.').take(3).collect::<Vec<_>>().join(".");
            let kode_kegiatan = baku.rsplit_once('.').map_or(baku.as_str(), |(k, _)| k).to_string();
            let nama = |p: &HashMap<String, String>, k: &String| p.get(&kunci_kode(k)).unwrap_or(k).clone();
            Letak {
                program: nama(&program, &kode_program), kegiatan: nama(&nama_kegiatan, &kode_kegiatan),
                bidang: bidang.cari(&baku).map(|b| b.nama.clone()), kode, kode_program, kode_kegiatan,
            }
        })
        .collect();
    sub.retain(|s| !s.rekening.is_empty());
    sub.sort_by(|a, b| a.kode.cmp(&b.kode));
    for s in &sub {
        if let Some(b) = &s.bidang {
            let n = ringkas.entry(b.clone()).or_default();
            n.0 += 1;
            n.1 += s.rekening.iter().map(|r| r.item.len()).sum::<usize>();
        }
    }
    let ringkas = ringkas
        .into_iter()
        .map(|(nama, (sub, item))| Bidang { masuk: masuk.remove(&nama).unwrap_or_default(), nama, sub, item })
        .collect();
    let gabungan = pengaturan(conn, "gabungan_fisik")?.unwrap_or_else(|| GABUNGAN[0].to_string());
    let penanda = pengaturan(conn, "penanda_laporan")?.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_else(|| Penanda {
        jabatan: "Kepala Dinas".into(), nama: String::new(),
    });
    let keuangan = conn
        .prepare(
            "SELECT kode_sub_kegiatan, MAX(uraian_sub_kegiatan), SUM(pagu), SUM(sd_lalu + nominal),
                    SUM(CASE WHEN gaji THEN pagu ELSE 0.0 END), SUM(CASE WHEN gaji THEN sd_lalu + nominal ELSE 0.0 END)
             FROM (SELECT *, kode_rekening LIKE '5.1.01.01%' OR kode_rekening LIKE '5.1.01.02%' AS gaji FROM realisasi_rekening)
             WHERE anggaran_id = ?1 AND bulan = ?2 GROUP BY kode_sub_kegiatan",
        )
        .and_then(|mut s| {
            s.query_map(params![anggaran_id, bulan], |r| {
                Ok(KeuanganSub {
                    kode: r.get(0)?, uraian: r.get(1)?, pagu: r.get(2)?, realisasi: r.get(3)?, pagu_gaji: r.get(4)?, realisasi_gaji: r.get(5)?,
                })
            })?
            .collect()
        })
        .map_err(e)?;
    Ok(DaftarFisik { tahun, dasar: dasar.nama, bidang: ringkas, sub, gabungan, keuangan, letak, penanda })
}

pub(super) fn pengaturan(conn: &Connection, kunci: &str) -> Hasil<Option<String>> {
    conn.query_row("SELECT nilai FROM pengaturan WHERE kunci = ?1", [kunci], |r| r.get(0)).optional().map_err(e)
}

pub(super) fn simpan_pengaturan(conn: &Connection, kunci: &str, nilai: &str) -> Hasil<()> {
    conn.execute("INSERT OR REPLACE INTO pengaturan (kunci, nilai) VALUES (?1, ?2)", [kunci, nilai]).map(|_| ()).map_err(e)
}

pub fn simpan_penanda(conn: &Connection, p: &Penanda) -> Hasil<()> {
    simpan_pengaturan(conn, "penanda_laporan", &serde_json::to_string(p).map_err(e)?)
}

/// Ganti cara menggabungkan item, untuk semua tahun anggaran.
pub fn atur_gabungan(conn: &Connection, cara: &str) -> Hasil<()> {
    if !GABUNGAN.contains(&cara) {
        return Err("Cara menggabungkan tidak dikenal".into());
    }
    simpan_pengaturan(conn, "gabungan_fisik", cara)
}

fn cari_rekening<'a>(sub: &'a mut SubFisik, kode: &str, uraian: &str) -> &'a mut RekeningFisik {
    let i = sub.rekening.iter().position(|r| r.kode == kode).unwrap_or_else(|| {
        sub.rekening.push(RekeningFisik {
            kode: kode.to_string(), uraian: uraian_tampil(kode, uraian.to_string()), nilai: 0.0, lpj: None, item: Vec::new(),
        });
        sub.rekening.len() - 1
    });
    &mut sub.rekening[i]
}

/// Ganti cara menghitung satu item. None mengembalikan ke bawaan menurut satuannya.
pub fn atur_cara(conn: &Connection, anggaran_id: i64, item_id: i64, cara: Option<Cara>) -> Hasil<()> {
    let Some(cara) = cara else {
        return conn.execute("DELETE FROM cara_fisik WHERE anggaran_id = ?1 AND item_id = ?2", params![anggaran_id, item_id])
            .map(|_| ()).map_err(e);
    };
    let satuan = cara.satuan.map(|s| rapikan(&s)).filter(|s| cara.metode == "A" && !s.is_empty());
    let target = cara.target.filter(|_| cara.metode == "B" || cara.metode == "A");
    let alasan = rapikan(&cara.alasan);
    match cara.metode.as_str() {
        "A" if target.is_some() != satuan.is_some() || target.is_some_and(|n| n <= 0.0) => {
            return Err("Isi jumlah dan satuan volumenya".into());
        }
        "B" if target.is_some_and(|n| n.fract() != 0.0 || !(1.0..=12.0).contains(&n)) => {
            return Err("Jumlah bulan layanan antara 1 dan 12".into());
        }
        "A" | "B" | "C" | "E" => {}
        _ => return Err("Cara menghitung tidak dikenal".into()),
    }
    if let Some(bulan) = cara.selesai {
        periksa_bulan(bulan)?;
        if alasan.is_empty() {
            return Err("Tulis alasan item ini dianggap selesai".into());
        }
    }
    conn.execute(
        "INSERT OR REPLACE INTO cara_fisik (anggaran_id, item_id, metode, target, satuan, selesai, alasan) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![anggaran_id, item_id, cara.metode, target, satuan, cara.selesai, alasan],
    ).map(|_| ()).map_err(e)
}

// ── Lembar isian ─────────────────────────────────────────────────────────────

/// Penanda di sel A1 yang tersembunyi. Di bawahnya tahun, bulan, dan nama bidang.
const PENANDA: &str = "aerarium-realisasi-fisik";
const PENANDA_LAMA: &str = "aerarium-realisasi-volume";
const BARIS_KEPALA: u32 = 5;
const KEPALA: [(&str, f64); 13] = [
    ("id", 8.0), ("Uraian", 40.0), ("Spesifikasi", 26.0), ("Kelompok", 24.0), ("Anggaran", 26.0), ("Diisi dalam", 14.0),
    ("Target setahun", 13.0), ("Sampai bulan lalu", 13.0), ("Bulan ini", 14.0), ("Nilai dibayar (Rp)", 16.0), ("Bukti", 26.0),
    ("Sisa", 13.0), ("Realisasi fisik", 10.0),
];
const UKURAN: u16 = 5;
const BULAN_INI: u16 = 8;
const NILAI: u16 = 9;
const BUKTI: u16 = 10;

/// Satu lembar per bidang di `folder`. Berkas yang sudah ada tidak ditimpa, karena mungkin
/// sudah berisi. Mengembalikan nama berkasnya.
pub fn buat_lembar(conn: &Connection, anggaran_id: i64, bulan: usize, folder: &str) -> Hasil<Vec<String>> {
    let d = daftar(conn, anggaran_id, bulan)?;
    if d.bidang.is_empty() {
        return Err("Belum ada sub kegiatan yang diberi bidang. Pasang dulu di Master Data, tab Bidang".into());
    }
    let jalur = super::jalur::baca(conn, d.tahun)?;
    let mut nama_berkas = Vec::new();
    for b in &d.bidang {
        let sub: Vec<&SubFisik> = d.sub.iter().filter(|s| s.bidang.as_ref() == Some(&b.nama)).collect();
        let mut buku = susun_lembar(&b.nama, d.tahun, bulan, &sub, &jalur).map_err(e)?;
        let aman: String = b.nama.chars().map(|c| if c.is_alphanumeric() || " .-_()".contains(c) { c } else { ' ' }).collect();
        let dasar = format!("Realisasi Fisik {} {} - {}", BULAN[bulan - 1], d.tahun, rapikan(&aman));
        let mut nama = format!("{dasar}.xlsx");
        let mut ke = 2;
        while Path::new(folder).join(&nama).exists() {
            nama = format!("{dasar} ({ke}).xlsx");
            ke += 1;
        }
        buku.save(Path::new(folder).join(&nama)).map_err(e)?;
        nama_berkas.push(nama);
    }
    Ok(nama_berkas)
}

fn susun_lembar(bidang: &str, tahun: i64, bulan: usize, sub: &[&SubFisik], jalur: &super::jalur::NamaJalur) -> Result<Workbook, XlsxError> {
    let mut buku = Workbook::new();
    let l = buku.add_worksheet().set_name("Isian")?;
    let garis = Format::new().set_border(FormatBorder::Thin).set_border_color(Color::RGB(0xBFBFBF)).set_align(FormatAlign::Top);
    let teks = garis.clone().set_text_wrap();
    let volume = garis.clone().set_num_format("#,##0.##");
    let rupiah = garis.clone().set_num_format("#,##0");
    let isian = |f: &Format| f.clone().set_background_color(Color::RGB(0xFFF8DC)).set_unlocked();
    let (isi_volume, isi_nilai, isi_teks) = (isian(&volume), isian(&rupiah), isian(&teks));
    let persen = garis.clone().set_num_format("0.00%");
    let kepala = garis.clone().set_bold().set_text_wrap().set_align(FormatAlign::Center).set_background_color(Color::RGB(0xD9E2EC));
    let judul_sub = garis.clone().set_bold().set_background_color(Color::RGB(0xE8EEF4));
    let judul_jalur = garis.clone().set_bold();
    let judul_rek = garis.clone().set_italic();

    l.write(0, 0, PENANDA)?;
    l.write(1, 0, tahun)?;
    l.write(2, 0, bulan as u32)?;
    l.write(3, 0, bidang)?;
    l.write_with_format(0, 1, format!("Realisasi fisik {} {tahun}", BULAN[bulan - 1]), &Format::new().set_bold().set_font_size(14))?;
    l.write_with_format(1, 1, bidang, &Format::new().set_bold())?;
    l.write(2, 1, "Isi kolom kuning untuk barang atau jasa yang sudah diterima bulan ini saja, walaupun belum dibayar. Tulis 0 kalau tidak ada.")?;
    l.write(3, 1, "Diisi dalam Bulan: tulis 1 kalau layanan sebulan ini diterima penuh. Diisi dalam %: tulis tambahan kemajuannya bulan ini.")?;
    l.write(4, 1, "Diisi dalam Rp: tulis nilai yang diterima menurut nota atau perjalanan yang selesai. Bukti: nomor BAST, nota, absensi, atau laporan.")?;
    for (k, (nama, lebar)) in KEPALA.iter().enumerate() {
        l.write_with_format(BARIS_KEPALA, k as u16, *nama, &kepala)?;
        l.set_column_width(k as u16, *lebar)?;
    }
    l.set_column_hidden(0)?;

    let akhir = KEPALA.len() as u16 - 1;
    let mut b = BARIS_KEPALA + 1;
    let judul = |l: &mut Worksheet, b: u32, t: String, f: &Format| -> Result<(), XlsxError> {
        l.merge_range(b, 1, b, akhir, &t, f).map(|_| ())
    };
    let mut sebelum = None;
    for s in sub {
        for k in jalur.kepala(&s.kode, sebelum) {
            judul(l, b, format!("{} {}", k.kode, k.nama), &judul_jalur)?;
            b += 1;
        }
        sebelum = Some(s.kode.as_str());
        judul(l, b, format!("{} {}", s.kode, s.uraian), &judul_sub)?;
        b += 1;
        for r in &s.rekening {
            judul(l, b, format!("{} {}", r.kode, r.uraian), &judul_rek)?;
            b += 1;
            for i in &r.item {
                l.write(b, 0, i.id as f64)?;
                let anggaran = format!("{} {} x Rp{}", angka(i.volume), i.satuan, angka(i.harga.round()));
                for (k, t) in [(1, &i.uraian), (2, &i.spesifikasi), (3, &i.kelompok), (4, &anggaran), (UKURAN, &i.ukuran)] {
                    l.write_with_format(b, k, t.as_str(), &teks)?;
                }
                l.write_with_format(b, 6, i.target, &volume)?;
                l.write_with_format(b, 7, i.sd_lalu, &volume)?;
                for (k, n, f) in [(BULAN_INI, i.bulan_ini, &isi_volume), (NILAI, i.nilai_ditulis, &isi_nilai)] {
                    match n {
                        Some(n) => l.write_with_format(b, k, n, f)?,
                        None => l.write_blank(b, k, f)?,
                    };
                }
                match i.bukti.iter().find(|(n, _)| *n == bulan) {
                    Some((_, t)) => l.write_with_format(b, BUKTI, t.as_str(), &isi_teks)?,
                    None => l.write_blank(b, BUKTI, &isi_teks)?,
                };
                let sampai = i.sd_lalu + i.bulan_ini.unwrap_or(0.0);
                let selesai = i.cara.selesai.is_some_and(|n| n <= bulan);
                let fisik = if i.target > 0.0 { (sampai / i.target).min(1.0) } else { 0.0 };
                l.write_with_format(b, 11, Formula::new(format!("=G{0}-H{0}-I{0}", b + 1)).set_result((i.target - sampai).to_string()), &volume)?;
                if selesai {
                    l.write_with_format(b, 12, 1, &persen)?;
                } else {
                    l.write_with_format(b, 12, Formula::new(format!("=IF(G{0}>0,MIN(1,(H{0}+I{0})/G{0}),0)", b + 1)).set_result(fisik.to_string()), &persen)?;
                }
                b += 1;
            }
        }
    }
    if b > BARIS_KEPALA + 1 {
        let aturan = DataValidation::new()
            .allow_decimal_number(DataValidationRule::GreaterThanOrEqualTo(0.0))
            .set_error_title("Isian tidak dikenali")?
            .set_error_message("Isi dengan angka, 0 atau lebih.")?;
        l.add_data_validation(BARIS_KEPALA + 1, BULAN_INI, b - 1, NILAI, &aturan)?;
    }
    l.set_freeze_panes(BARIS_KEPALA + 1, 2)?;
    l.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_repeat_rows(BARIS_KEPALA, BARIS_KEPALA)?;
    // Tanpa kata sandi: hanya mencegah kolom lain terhapus tidak sengaja
    l.protect();
    Ok(buku)
}

// ── Masukkan lembar ──────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct LembarMasuk {
    pub bidang: String,
    pub bulan: usize,
    pub terisi: usize,
    pub kosong: usize,
    /// Item di lembar yang sudah tidak ada di anggaran, jadi tidak disimpan
    pub tidak_dikenali: Vec<String>,
}

struct Isian {
    baris: u32,
    id: i64,
    uraian: String,
    ukuran: String,
    bulan_ini: Option<f64>,
    nilai: Option<f64>,
    bukti: String,
}

fn baca_lembar(path: &str) -> Hasil<(i64, usize, String, Vec<Isian>)> {
    let mut buku: Xlsx<_> = open_workbook(path).map_err(|g| format!("Berkas tidak bisa dibuka: {g}"))?;
    let lembar: Vec<Range<Data>> = buku.worksheets().into_iter().map(|(_, r)| r).collect();
    if lembar.iter().any(|r| r.get_value((0, 0)).is_some_and(|c| c.to_string() == PENANDA_LAMA)) {
        return Err("Lembar ini dari versi sebelumnya. Buat lembar baru, lalu pindahkan isinya".into());
    }
    let r = lembar.iter().find(|r| r.get_value((0, 0)).is_some_and(|c| c.to_string() == PENANDA))
        .ok_or("Bukan lembar realisasi fisik yang dibuat Aerarium")?;
    let sel = |b: u32, k: u16| r.get_value((b, k as u32)).map(|c| rapikan(&c.to_string())).unwrap_or_default();
    if KEPALA.iter().enumerate().any(|(k, (nama, _))| sel(BARIS_KEPALA, k as u16) != *nama) {
        return Err("Susunan kolomnya sudah berubah dari lembar aslinya".into());
    }
    let tahun = sel(1, 0).parse().map_err(|_| "Tahun lembar tidak terbaca")?;
    let bulan = sel(2, 0).parse().map_err(|_| "Bulan lembar tidak terbaca")?;
    periksa_bulan(bulan)?;
    let angka = |b: u32, k: u16| -> Hasil<Option<f64>> {
        let n = match r.get_value((b, k as u32)) {
            None | Some(Data::Empty) => return Ok(None),
            Some(Data::Float(n)) => Some(*n),
            Some(Data::Int(n)) => Some(*n as f64),
            Some(c) if c.to_string().trim().is_empty() => return Ok(None),
            Some(c) => baca_nominal(&c.to_string()),
        };
        // Nomor baris di pesan mengikuti Excel, yang mulai dari 1
        n.filter(|n| n.is_finite() && *n >= 0.0).map(Some)
            .ok_or_else(|| format!("{} di baris {} tidak dikenali: \"{}\"", KEPALA[k as usize].0, b + 1, sel(b, k)))
    };
    let mut isian = Vec::new();
    for b in BARIS_KEPALA + 1..=r.end().map_or(0, |a| a.0) {
        let (bulan_ini, nilai, bukti) = (angka(b, BULAN_INI)?, angka(b, NILAI)?, sel(b, BUKTI));
        match sel(b, 0).parse::<f64>() {
            Ok(id) => isian.push(Isian { baris: b + 1, id: id as i64, uraian: sel(b, 1), ukuran: sel(b, UKURAN), bulan_ini, nilai, bukti }),
            Err(_) if bulan_ini.is_some() || nilai.is_some() => {
                return Err(format!("Baris {} ditambahkan sendiri, jadi itemnya tidak dikenali", b + 1));
            }
            Err(_) => {}
        }
    }
    Ok((tahun, bulan, sel(3, 0), isian))
}

/// Simpan semua lembar, atau tidak satu pun bila ada yang tidak bisa dibaca. Isian bulan yang
/// sama untuk item di lembar itu diganti.
pub fn masukkan(conn: &Connection, anggaran_id: i64, paths: &[String]) -> Hasil<Vec<LembarMasuk>> {
    let tx = conn.unchecked_transaction().map_err(e)?;
    let mut hasil: Vec<LembarMasuk> = Vec::new();
    for path in paths {
        let nama = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let masuk = masukkan_satu(&tx, anggaran_id, path).map_err(|g| format!("{nama}: {g}"))?;
        if hasil.iter().any(|h| h.bidang == masuk.bidang && h.bulan == masuk.bulan) {
            return Err(format!("{nama}: ada dua lembar {} {} yang dipilih", masuk.bidang, BULAN[masuk.bulan - 1]));
        }
        hasil.push(masuk);
    }
    tx.commit().map_err(e)?;
    Ok(hasil)
}

fn masukkan_satu(conn: &Connection, anggaran_id: i64, path: &str) -> Hasil<LembarMasuk> {
    let (tahun, bulan, bidang, isian) = baca_lembar(path)?;
    let d = daftar(conn, anggaran_id, bulan)?;
    if tahun != d.tahun {
        return Err(format!("lembar ini untuk tahun {tahun}, sedangkan tahun yang aktif {}", d.tahun));
    }
    let item: HashMap<i64, (&str, &str, &Item)> = d.sub.iter()
        .flat_map(|s| s.rekening.iter().flat_map(move |r| r.item.iter().map(move |i| (i.id, (s.kode.as_str(), r.kode.as_str(), i)))))
        .collect();
    let mut m = LembarMasuk { bidang, bulan, terisi: 0, kosong: 0, tidak_dikenali: Vec::new() };
    for x in &isian {
        let Some((sub, rekening, i)) = item.get(&x.id).filter(|(_, _, i)| rapikan(&i.uraian) == x.uraian) else {
            if x.bulan_ini.is_some() || x.nilai.is_some() {
                m.tidak_dikenali.push(x.uraian.clone());
            }
            continue;
        };
        if rapikan(&i.ukuran) != x.ukuran {
            return Err(format!("Cara menghitung {} sudah diganti sejak lembar ini dibuat. Buat lembar baru, lalu pindahkan isinya", i.uraian));
        }
        conn.execute("DELETE FROM realisasi_volume WHERE anggaran_id = ?1 AND item_id = ?2 AND bulan = ?3", params![anggaran_id, x.id, bulan])
            .map_err(e)?;
        let fisik = match (x.bulan_ini, x.nilai) {
            (Some(n), _) => n,
            (None, None) if x.bukti.is_empty() => {
                m.kosong += 1;
                continue;
            }
            _ => return Err(format!("Kolom Bulan ini di baris {} belum diisi. Tulis 0 kalau hanya ada pembayaran", x.baris)),
        };
        if i.cara.metode == "C" && i.sd_lalu + fisik > 100.005 {
            return Err(format!("Kemajuan di baris {} menjadi lebih dari 100%. Isi tambahannya bulan ini saja", x.baris));
        }
        // Harga menurut satuan metodenya. Kemajuan pekerjaan tidak menunjukkan yang sudah dibayar.
        let harga = match i.cara.metode.as_str() {
            "C" => 0.0,
            _ if i.target > 0.0 => i.volume * i.harga / i.target,
            _ => i.harga,
        };
        conn.execute(
            "INSERT INTO realisasi_volume
                (anggaran_id, item_id, bulan, kode_sub_kegiatan, kode_rekening, uraian, satuan, volume, nilai, harga, target, bukti)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![anggaran_id, x.id, bulan, sub, rekening, i.uraian, i.ukuran, fisik, x.nilai, harga, i.target, x.bukti],
        ).map_err(e)?;
        m.terisi += 1;
    }
    if m.terisi == 0 && m.tidak_dikenali.is_empty() {
        return Err("belum ada yang diisi. Tulis 0 kalau memang tidak ada yang diterima".into());
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUB: &str = "2.13.01.2.01.0001";
    const LAIN: &str = "2.13.02.2.01.0001";
    const ATK: &str = "5.1.02.01.001.00024";
    const JASA: &str = "5.1.02.02.001.00061";

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::siapkan(&conn, None).unwrap();
        conn.execute_batch(&format!("
            INSERT INTO tahun_anggaran (id, tahun) VALUES (1, 2030);
            INSERT INTO anggaran (id, tahun_anggaran_id) VALUES (1, 1);
            INSERT INTO master_program (id, kode, uraian) VALUES (1, '2.13.01', 'Penunjang'), (2, '2.13.02', 'Penataan Desa');
            INSERT INTO master_kegiatan (id, master_program_id, kode, uraian) VALUES (1, 1, 'K', 'K'), (2, 2, 'L', 'L');
            INSERT INTO master_sub_kegiatan (id, master_kegiatan_id, kode, uraian) VALUES (1, 1, '{SUB}', 'S'), (2, 2, '{LAIN}', 'T');
            INSERT INTO rekening (id, kode, uraian, level) VALUES (901, '{ATK}', 'ATK', 6), (902, '{JASA}', 'Jasa', 6), (903, '5.1.01.01.001.00001', 'Gaji', 6);
            INSERT INTO anggaran_sub_kegiatan (id, anggaran_id, master_sub_kegiatan_id, pagu) VALUES (1, 1, 1, 0), (2, 1, 2, 0);
            INSERT INTO rincian_rekening (id, anggaran_sub_kegiatan_id, rekening_id) VALUES (1, 1, 901), (2, 1, 902), (3, 2, 901), (4, 1, 903);
            INSERT INTO rincian_pengelompokan (id, rincian_rekening_id, label) VALUES (1, 1, 'x'), (2, 2, 'x'), (3, 3, 'x'), (4, 4, 'x');
            INSERT INTO rincian_keterangan (id, rincian_pengelompokan_id, label) VALUES (1, 1, 'x'), (2, 2, 'y'), (3, 3, 'x'), (4, 4, 'x');
            INSERT INTO rincian_item (id, rincian_keterangan_id, uraian, satuan, volume, koef2, satuan2, harga, ppn) VALUES
                (1, 1, 'Kertas', 'Rim', 10, NULL, NULL, 100, 10), (2, 1, 'Snack', 'Orang', 3, 10, 'Kali', 20, 0),
                (3, 2, 'Tagihan Listrik', 'Tahun', 1, NULL, NULL, 12000, 0), (4, 3, 'Pena', 'Buah', 5, NULL, NULL, 10, 0),
                (5, 4, 'Gaji', 'Tahun', 1, NULL, NULL, 999, 0);
        ")).unwrap();
        conn
    }

    fn folder(nama: &str) -> String {
        let f = std::env::temp_dir().join(format!("aerarium-volume-{}-{nama}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir(&f).unwrap();
        f.to_string_lossy().into_owned()
    }

    /// Salin lembar dengan isian (id, volume, nilai), seperti yang dilakukan bidang di Excel
    fn isi(asal: &str, tujuan: &str, isian: &[(f64, Option<f64>, Option<f64>)]) -> String {
        let mut buku: Xlsx<_> = open_workbook(asal).unwrap();
        let r = buku.worksheets().remove(0).1;
        let mut baru = Workbook::new();
        let l = baru.add_worksheet();
        for (b, k, c) in r.cells() {
            let (b, k) = (b as u32 + r.start().unwrap().0, k as u16);
            match c {
                Data::Float(n) => l.write(b, k, *n).map(|_| ()).unwrap(),
                Data::Empty => {}
                c => l.write(b, k, c.to_string()).map(|_| ()).unwrap(),
            }
            if let (0, Data::Float(id)) = (k, c) {
                if let Some((_, volume, nilai)) = isian.iter().find(|x| x.0 == *id && b > BARIS_KEPALA) {
                    if let Some(n) = volume { l.write(b, BULAN_INI, *n).unwrap(); }
                    if let Some(n) = nilai { l.write(b, NILAI, *n).unwrap(); }
                }
            }
        }
        let path = Path::new(asal).with_file_name(tujuan);
        baru.save(&path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn item(d: &DaftarFisik, id: i64) -> Item {
        d.sub.iter().flat_map(|s| &s.rekening).flat_map(|r| &r.item).find(|i| i.id == id).unwrap().clone()
    }

    #[test]
    fn lembar_dibuat_per_bidang_diisi_lalu_masuk_kembali() {
        let conn = db();
        let f = folder("bolakbalik");
        // Program penunjang bawaannya sekretariat; yang lain menunggu diatur
        assert_eq!(buat_lembar(&conn, 1, 1, &f).unwrap(), ["Realisasi Fisik Januari 2030 - Sekretariat.xlsx"]);
        let pemdes = bidang::simpan(&conn, None, "Bidang Pemdes/Aset").unwrap();
        bidang::pasang(&conn, &[LAIN.into()], Some(pemdes)).unwrap();
        // Lembar lama tidak ditimpa
        let nama = buat_lembar(&conn, 1, 1, &f).unwrap();
        assert_eq!(nama, ["Realisasi Fisik Januari 2030 - Bidang Pemdes Aset.xlsx", "Realisasi Fisik Januari 2030 - Sekretariat (2).xlsx"]);
        let sekre = format!("{f}/{}", nama[1]);
        assert!(masukkan(&conn, 1, &[sekre.clone()]).unwrap_err().contains("belum ada yang diisi"));

        let jan = isi(&sekre, "jan.xlsx", &[(1.0, Some(4.0), None), (2.0, Some(12.0), Some(200.0)), (3.0, Some(1.0), Some(900.0))]);
        let m = masukkan(&conn, 1, &[jan]).unwrap();
        assert_eq!((m[0].bidang.as_str(), m[0].bulan, m[0].terisi, m[0].kosong), ("Sekretariat", 1, 3, 0));

        // Februari sudah memuat yang terpakai di Januari
        let nama = buat_lembar(&conn, 1, 2, &f).unwrap();
        let feb = isi(&format!("{f}/{}", nama[1]), "feb.xlsx", &[(1.0, Some(7.0), None), (2.0, Some(0.0), None)]);
        assert_eq!(masukkan(&conn, 1, &[feb.clone()]).unwrap()[0].kosong, 1);
        // Memasukkan ulang mengganti, bukan menambah
        masukkan(&conn, 1, &[feb]).unwrap();
        conn.execute("INSERT INTO realisasi_rekening VALUES (1, ?1, ?2, 2, 900, 700, 0, '', '', '')", [SUB, ATK]).unwrap();

        let d = daftar(&conn, 1, 2).unwrap();
        assert_eq!((d.keuangan.len(), d.keuangan[0].pagu, d.keuangan[0].realisasi), (1, 0.0, 1600.0));
        assert_eq!((d.keuangan[0].pagu_gaji, d.keuangan[0].realisasi_gaji), (0.0, 0.0));
        let letak = d.letak.iter().find(|l| l.kode == d.sub[0].kode).unwrap();
        assert_eq!((letak.bidang.clone(), letak.program.clone()), (d.sub[0].bidang.clone(), d.sub[0].program.clone()));
        assert!(letak.kode.starts_with(&letak.kode_kegiatan) && letak.kode_kegiatan.starts_with(&letak.kode_program));
        assert_eq!(d.gabungan, "pagu");
        atur_gabungan(&conn, "rata").unwrap();
        assert!(atur_gabungan(&conn, "lain").is_err());
        assert_eq!(daftar(&conn, 1, 2).unwrap().gabungan, "rata");
        let kertas = item(&d, 1);
        assert_eq!((kertas.volume, kertas.sd_lalu, kertas.bulan_ini), (10.0, 4.0, Some(7.0)));
        assert!((kertas.nilai - 1210.0).abs() < 0.001);
        assert_eq!((item(&d, 2).volume, item(&d, 2).satuan.as_str(), item(&d, 2).nilai), (30.0, "Orang x Kali", 200.0));
        let listrik = item(&d, 3);
        assert_eq!((listrik.cara.metode.as_str(), listrik.target, listrik.sd_lalu, listrik.nilai), ("B", 12.0, 1.0, 900.0));
        let atk = &d.sub[0].rekening[0];
        assert_eq!((atk.lpj, atk.nilai.round()), (Some(1600.0), 1410.0));
        // Gaji tidak ikut
        assert_eq!(d.sub[0].rekening.iter().map(|r| r.kode.as_str()).collect::<Vec<_>>(), [ATK, JASA]);
        let sekretariat = d.bidang.iter().find(|b| b.nama == "Sekretariat").unwrap();
        assert_eq!((sekretariat.sub, sekretariat.item, sekretariat.masuk.iter().flatten().count()), (1, 3, 2));
        // Bulan yang dilihat membatasi hitungannya
        assert_eq!(item(&daftar(&conn, 1, 1).unwrap(), 1).nilai.round(), 440.0);
    }

    #[test]
    fn lembar_yang_salah_ditolak_dan_item_terhapus_tetap_terlihat() {
        let conn = db();
        let f = folder("salah");
        let asal = format!("{f}/{}", buat_lembar(&conn, 1, 3, &f).unwrap()[0]);
        let tanpa_volume = isi(&asal, "a.xlsx", &[(1.0, None, Some(500.0))]);
        assert!(masukkan(&conn, 1, &[tanpa_volume]).unwrap_err().contains("Bulan ini di baris"));
        let benar = isi(&asal, "b.xlsx", &[(1.0, Some(1.0), None), (2.0, Some(2.0), None)]);
        assert!(masukkan(&conn, 1, &[benar.clone(), benar.clone()]).unwrap_err().contains("dua lembar"));
        assert_eq!(item(&daftar(&conn, 1, 3).unwrap(), 1).bulan_ini, None);
        masukkan(&conn, 1, &[benar.clone()]).unwrap();

        conn.execute("DELETE FROM rincian_item WHERE id = 1", []).unwrap();
        let d = daftar(&conn, 1, 3).unwrap();
        assert_eq!((item(&d, 1).volume, item(&d, 1).bulan_ini), (0.0, Some(1.0)));
        conn.execute("DELETE FROM realisasi_volume", []).unwrap();
        assert_eq!(masukkan(&conn, 1, &[benar.clone()]).unwrap()[0].tidak_dikenali, ["Kertas"]);
        conn.execute("UPDATE tahun_anggaran SET tahun = 2031", []).unwrap();
        assert!(masukkan(&conn, 1, &[benar]).unwrap_err().contains("2030"));
    }

    #[test]
    fn metode_ditebak_dari_satuan_dan_nama() {
        for (satuan, nama, metode) in [
            ("Rim", "Kertas", "A"), ("Orang / Hari x Kali", "Uang harian", "A"), ("Paket", "Banten Purnama Tilem", "A"),
            ("Bulan", "Internet", "B"), ("Orang / Bulan", "Honorarium", "B"), ("Tahun", "Belanja Tagihan Listrik", "B"),
            ("Tahun", "Belanja Bahan Bakar", "E"), ("Dokumen", "Kajian", "C"),
        ] {
            assert_eq!(metode_bawaan(satuan, nama), metode, "{satuan} {nama}");
        }
        let cara = |metode: &str| Cara { metode: metode.into(), target: None, satuan: None, selesai: None, alasan: String::new() };
        assert_eq!(ukuran(&cara("B"), 24.0, "Orang / Bulan", 1.0), ("Orang / Bulan".into(), 24.0));
        assert_eq!(ukuran(&cara("B"), 1.0, "Tahun", 1.0), ("Bulan".into(), 12.0));
        assert_eq!(ukuran(&cara("E"), 1.0, "Tahun", 20_000_000.0), ("Rp".into(), 20_000_000.0));
    }

    #[test]
    fn volume_setahun_bisa_dirinci_dan_item_dinyatakan_selesai() {
        let conn = db();
        let f = folder("rinci");
        let cara = |target, satuan: Option<&str>, selesai, alasan: &str| {
            Some(Cara { metode: "A".into(), target, satuan: satuan.map(Into::into), selesai, alasan: alasan.into() })
        };
        assert!(atur_cara(&conn, 1, 3, cara(Some(20.0), None, None, "")).is_err());
        assert!(atur_cara(&conn, 1, 3, cara(Some(20.0), Some("Stel"), Some(1), " ")).is_err());
        atur_cara(&conn, 1, 3, cara(Some(20.0), Some("Stel"), Some(1), "Cukup")).unwrap();
        let asal = format!("{f}/{}", buat_lembar(&conn, 1, 1, &f).unwrap()[0]);
        masukkan(&conn, 1, &[isi(&asal, "a.xlsx", &[(3.0, Some(5.0), None)])]).unwrap();
        let i = item(&daftar(&conn, 1, 1).unwrap(), 3);
        assert_eq!((i.ukuran.as_str(), i.target, i.bulan_ini, i.nilai, i.cara.selesai), ("Stel", 20.0, Some(5.0), 3000.0, Some(1)));
        // Kembali ke nilai yang diterima: seperempat dari 12.000
        atur_cara(&conn, 1, 3, Some(Cara { metode: "E".into(), target: None, satuan: None, selesai: None, alasan: String::new() })).unwrap();
        assert_eq!(item(&daftar(&conn, 1, 1).unwrap(), 3).bulan_ini, Some(3000.0));
    }

    #[test]
    fn metode_yang_diganti_tidak_mengubah_persentasenya() {
        let conn = db();
        let f = folder("metode");
        let cara = |metode: &str, target| Some(Cara { metode: metode.into(), target, satuan: None, selesai: None, alasan: "x".into() });
        atur_cara(&conn, 1, 1, cara("C", None)).unwrap();
        assert!(atur_cara(&conn, 1, 3, cara("B", Some(13.0))).is_err());
        let asal = format!("{f}/{}", buat_lembar(&conn, 1, 1, &f).unwrap()[0]);
        let lebih = isi(&asal, "a.xlsx", &[(1.0, Some(101.0), None)]);
        assert!(masukkan(&conn, 1, &[lebih]).unwrap_err().contains("lebih dari 100%"));
        let benar = isi(&asal, "b.xlsx", &[(1.0, Some(40.0), Some(500.0))]);
        masukkan(&conn, 1, &[benar.clone()]).unwrap();
        let kertas = item(&daftar(&conn, 1, 1).unwrap(), 1);
        assert_eq!((kertas.target, kertas.bulan_ini, kertas.nilai), (100.0, Some(40.0), 500.0));

        // Kembali ke volume: 40% dari 10 rim. Lembar yang dibuat sebelumnya tidak bisa dipakai lagi
        atur_cara(&conn, 1, 1, None).unwrap();
        let kertas = item(&daftar(&conn, 1, 1).unwrap(), 1);
        assert_eq!((kertas.ukuran.as_str(), kertas.target, kertas.bulan_ini), ("Rim", 10.0, Some(4.0)));
        assert!(masukkan(&conn, 1, &[benar]).unwrap_err().contains("sudah diganti"));

        // Volume yang dicatat sebelum ada metode dibaca sebagai bagian dari volume anggarannya
        conn.execute("INSERT INTO realisasi_volume (anggaran_id, item_id, bulan, kode_sub_kegiatan, kode_rekening, uraian, satuan, volume, harga)
             VALUES (1, 3, 1, ?1, ?2, 'Listrik', 'Tahun', 0.25, 12000)", [SUB, JASA]).unwrap();
        let listrik = item(&daftar(&conn, 1, 1).unwrap(), 3);
        assert_eq!((listrik.bulan_ini, listrik.nilai), (Some(3.0), 3000.0));
    }
}
